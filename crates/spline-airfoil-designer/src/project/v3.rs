//! Project files of formats 3 and 4: one strict UTF-8 JSON object whose
//! first member is `"format_version": 4` (`3` in a file of format 3; files
//! written before the version was a counting integer have `"3.x.y"`),
//! shaped the way the project is (an airfoil holds its runs and searches,
//! a search its fits) and written one compact record per line. Format 4
//! is format 3 with the references of a mix to the runs it was mixed of
//! (and their locks): a file of format 3 is one of format 4 whose mixes
//! name no runs, and both are read by one reader.
//!
//! [`open`] sends a file to the reader of its format by its first member.
//! [`ProjectReader`] reads formats 3 and 4 a unit at a time: a member of the head,
//! a member of an airfoil's head, a run, or a search with its fits. A unit
//! is found with a scanner that looks at brackets and strings only, so
//! where the lines break does not matter, and decoded once from its own
//! slice into typed records. The reader checks each unit as it comes and
//! stops at the first error; it never repairs anything.
//! [`ProjectWriter`] writes a project a unit at a time to a [`Sink`],
//! checking each unit with the reader's own checks first, so that it never
//! writes a file the reader would refuse.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use bspline_varpro::KnotPlacement;
use serde::de::{self, DeserializeOwned, Deserializer, MapAccess, SeqAccess, Unexpected, Visitor};
use serde::ser::{SerializeSeq, Serializer};
use serde::{Deserialize, Serialize};
use serde_json::error::Category;

use super::import::Import;
use super::legacy::{skip_space, value_end};
use super::model::{AirfoilKey, AlignTo, LoadedProject, MixSource, ProjectAirfoil, ProjectFile, Run, Search, SearchOutcomeStored, Transform};
use super::places::{self, Nth};
use super::{now_iso, platform};
use crate::formatting::one_line;
use crate::analysis::{FairnessReport, JunctionReport, JunctionSize, Report, ShapeReport};
use crate::geometry::{Chord, Cut, Outline, Place, Seam};
use crate::models::{
    FitResult, IterationRecord, Junction, OptimizationConfig, OptimizerType, Parameterization, SplineConfig, ToleranceMetric,
};
use crate::{bail, Error, Result, Vec2};

/// The version this module writes, a counting integer: `4`, written as
/// the JSON integer. It reads that, `3`, and the texts `"3.y.z"` format 3
/// was written with before, ignoring the keys it does not know.
pub const FORMAT_VERSION: &str = "4";

/// The oldest and the newest major version [`ProjectReader`] reads.
const READ_MAJORS: std::ops::RangeInclusive<u32> = 3..=4;

/// Whether a file whose format_version has major `major` is read by
/// [`ProjectReader`] (3 and 4), and must then begin with its version.
pub(crate) fn read_here(major: u32) -> bool {
    READ_MAJORS.contains(&major)
}

const BOM: &[u8] = b"\xef\xbb\xbf";

/// The writer hands its bytes to the sink in chunks of about this size.
const CHUNK: usize = 1 << 20;

// ---------------------------------------------------------------------------
// Opening

/// A project file opened to be read in steps into a [`ProjectFile`], by
/// the reader of its format. Reading it is [`Self::advance`] until that
/// says it is done, then [`Self::finish`]; dropping it gives the reading
/// up.
pub enum Opened {
    /// Formats 3 and 4.
    Current(ProjectReader),
    /// Formats 1 and 2, read by the reader of release 0.2 and imported.
    Older(Import),
}

impl Opened {
    /// The share of the reading that is done, 0 to 1.
    pub fn progress(&self) -> f32 {
        match self {
            Opened::Current(reader) => reader.progress(),
            Opened::Older(import) => import.progress(),
        }
    }

    /// Reads on by one step; false when the file is read, or an error was
    /// found.
    pub fn advance(&mut self) -> bool {
        match self {
            Opened::Current(reader) => reader.advance(),
            Opened::Older(import) => import.advance(),
        }
    }

    /// The project of the file, with what an import changed on the way.
    /// Errors name the place that is wrong.
    pub fn finish(self) -> Result<LoadedProject> {
        match self {
            Opened::Current(reader) => reader.finish(),
            Opened::Older(import) => import.finish(),
        }
    }
}

/// Opens the bytes of a project file. A byte order mark is skipped and
/// what is not UTF-8 is refused, the same on desktop and in the browser. A
/// file whose first member is a format_version of major 3 or 4 goes to
/// [`ProjectReader`]; any other to the reader of formats 1 and 2, which
/// takes its members in any order and a file without a version for one of
/// 1.0.0, and then to the [`Import`]. A version above 4, or one that does
/// not parse, is refused here.
pub fn open(mut bytes: Vec<u8>) -> Result<Opened> {
    if bytes.starts_with(BOM) {
        bytes.drain(..BOM.len());
    }
    let text = String::from_utf8(bytes).map_err(|e| Error::new(super::legacy::not_a_project(&utf8_problem(e.utf8_error()))))?;
    let Some((start, end)) = first_version(text.as_bytes()) else {
        return Ok(Opened::Older(Import::new(text)));
    };
    // A value that is not JSON is the older reader's to say.
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&text.as_bytes()[start..end]) else {
        return Ok(Opened::Older(Import::new(text)));
    };
    // As the older reader takes a version that is not a text.
    let version = match &value {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let major: Option<u32> = version.split('.').next().and_then(|m| m.trim().parse().ok());
    match major {
        None => {
            bail!("{}", crate::i18n::tf("core-project-version-invalid", &[("version", bspline_varpro::numfmt::quoted(&version).into())]))
        }
        Some(major) if major > *READ_MAJORS.end() => {
            bail!("{}", crate::i18n::tf("core-project-version-unsupported", &[("version", version.as_str().into())]))
        }
        Some(major) if read_here(major) => Ok(Opened::Current(ProjectReader::new(text.into_bytes(), start, end))),
        Some(_) => Ok(Opened::Older(Import::new(text))),
    }
}

/// What std says of text that is not UTF-8, in the active language.
fn utf8_problem(e: std::str::Utf8Error) -> String {
    match e.error_len() {
        Some(length) => crate::i18n::tf("core-utf8-invalid", &[("length", length.into()), ("index", e.valid_up_to().into())]),
        None => crate::i18n::tf("core-utf8-incomplete", &[("index", e.valid_up_to().into())]),
    }
}

/// Where the value of the text's first member is, when that member is
/// format_version.
fn first_version(bytes: &[u8]) -> Option<(usize, usize)> {
    let brace = skip_space(bytes, 0);
    (bytes.get(brace) == Some(&b'{')).then_some(())?;
    let quote = skip_space(bytes, brace + 1);
    (bytes.get(quote) == Some(&b'"')).then_some(())?;
    let key_end = value_end(bytes, quote)?;
    let key: String = serde_json::from_slice(&bytes[quote..key_end]).ok()?;
    (key == "format_version").then_some(())?;
    let colon = skip_space(bytes, key_end);
    (bytes.get(colon) == Some(&b':')).then_some(())?;
    let start = skip_space(bytes, colon + 1);
    Some((start, value_end(bytes, start)?))
}

// ---------------------------------------------------------------------------
// The values of the file

/// A float of the file: any JSON number, or one of the strings "NaN",
/// "Infinity" and "-Infinity", which is how a non-finite float is written
/// (JSON has no other way, and null would lose which one it was). Every
/// NaN is written "NaN" and read as `f64::NAN`: its sign and payload are
/// not kept, so that the file says only what JSON's numbers could.
#[derive(Debug, Clone, Copy)]
struct F64(f64);

impl<'de> Deserialize<'de> for F64 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Float;
        impl Visitor<'_> for Float {
            type Value = F64;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a number or 'NaN', 'Infinity' or '-Infinity'")
            }

            fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<F64, E> {
                Ok(F64(v))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<F64, E> {
                Ok(F64(v as f64))
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<F64, E> {
                Ok(F64(v as f64))
            }

            fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<F64, E> {
                match v {
                    "NaN" => Ok(F64(f64::NAN)),
                    "Infinity" => Ok(F64(f64::INFINITY)),
                    "-Infinity" => Ok(F64(f64::NEG_INFINITY)),
                    _ => Err(E::invalid_value(Unexpected::Str(v), &self)),
                }
            }
        }
        deserializer.deserialize_any(Float)
    }
}

impl Serialize for F64 {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        match self.0 {
            v if v.is_finite() => serializer.serialize_f64(v),
            v if v.is_nan() => serializer.serialize_str("NaN"),
            v if v > 0.0 => serializer.serialize_str("Infinity"),
            _ => serializer.serialize_str("-Infinity"),
        }
    }
}

/// The format_version of a file of format 3 or 4: the integer 3 or 4, or a
/// text of major 3 (`"3.0.0"`), as files were written before the version
/// was a counting integer; as its text.
#[derive(Debug)]
struct Version(String);

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Text;
        impl Visitor<'_> for Text {
            type Value = Version;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("the integer 3 or 4, or a version text")
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<Version, E> {
                Ok(Version(v.to_string()))
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<Version, E> {
                Ok(Version(v.to_string()))
            }

            fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Version, E> {
                Ok(Version(v.into()))
            }
        }
        deserializer.deserialize_any(Text)
    }
}

/// A whole number of the file: a JSON integer, without a fraction or an
/// exponent (6.0 is none), in the range of `T`.
#[derive(Debug, Clone, Copy)]
struct Whole<T>(T);

/// The integers of the file.
trait Integer: Sized + TryFrom<u64> + TryFrom<i64> {
    /// Its range, as errors say it.
    const RANGE: &'static str;
}

impl Integer for u32 {
    const RANGE: &'static str = "a whole number from 0 to 4294967295";
}

impl Integer for i32 {
    const RANGE: &'static str = "a whole number from -2147483648 to 2147483647";
}

impl<'de, T: Integer> Deserialize<'de> for Whole<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Number<T>(PhantomData<T>);
        impl<T: Integer> Visitor<'_> for Number<T> {
            type Value = Whole<T>;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a whole number")
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<Whole<T>, E> {
                T::try_from(v).map(Whole).map_err(|_| E::invalid_value(Unexpected::Unsigned(v), &T::RANGE))
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<Whole<T>, E> {
                T::try_from(v).map(Whole).map_err(|_| E::invalid_value(Unexpected::Signed(v), &T::RANGE))
            }
        }
        deserializer.deserialize_any(Number(PhantomData))
    }
}

/// A list of the file.
#[derive(Debug)]
struct List<T>(Vec<T>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for List<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Items<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Items<T> {
            type Value = List<T>;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a list")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<List<T>, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element()? {
                    items.push(item);
                }
                Ok(List(items))
            }
        }
        deserializer.deserialize_seq(Items(PhantomData))
    }
}

/// Points as one flat list: x0, y0, x1, y1, ...
#[derive(Debug)]
struct Flat(Vec<Vec2>);

impl<'de> Deserialize<'de> for Flat {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let List(values) = List::<F64>::deserialize(deserializer)?;
        if values.len() % 2 != 0 {
            return Err(de::Error::invalid_length(values.len(), &"an even number of coordinates"));
        }
        Ok(Flat(values.chunks(2).map(|xy| Vec2::new(xy[0].0, xy[1].0)).collect()))
    }
}

/// A continuity: G (geometric) or C (parametric), then the order, 0 to 3.
#[derive(Debug)]
struct Spec(Junction);

impl Serialize for Spec {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Spec {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Text;
        impl Visitor<'_> for Text {
            type Value = Spec;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a continuity such as G2 or C1")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Spec, E> {
                // As it is written, not in lower case.
                let read = v.parse::<Junction>().ok().filter(|j| j.to_string() == v);
                read.map(Spec).ok_or_else(|| E::invalid_value(Unexpected::Str(v), &self))
            }
        }
        deserializer.deserialize_str(Text)
    }
}

/// Says "`a` or `b`", or "one of `a`, `b`, `c`".
fn one_of(f: &mut fmt::Formatter, names: &[&str]) -> fmt::Result {
    match names {
        [a] => write!(f, "`{a}`"),
        [a, b] => write!(f, "`{a}` or `{b}`"),
        _ => write!(f, "one of {}", names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ")),
    }
}

/// A type of the file that is one of a few names, each standing for a
/// value of the model.
macro_rules! names {
    ($(#[$meta:meta])* $name:ident: $model:ty { $($text:literal => $value:expr),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy)]
        struct $name($model);

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
                struct Name;
                impl Visitor<'_> for Name {
                    type Value = $name;

                    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                        one_of(f, &[$($text),+])
                    }

                    fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<$name, E> {
                        match v {
                            $($text => Ok($name($value)),)+
                            _ => Err(E::unknown_variant(v, &[$($text),+])),
                        }
                    }
                }
                deserializer.deserialize_str(Name)
            }
        }
    };
}

names!(OptimizerName: OptimizerType { "gn-varpro" => OptimizerType::VarPro, "direct-lsq" => OptimizerType::DirectLsq });
names!(ParameterizationName: Parameterization { "centripetal" => Parameterization::Centripetal, "arc_length" => Parameterization::ArcLength });
names!(MetricName: ToleranceMetric { "max_deviation" => ToleranceMetric::MaxDeviation, "rms_deviation" => ToleranceMetric::RmsDeviation });
names!(PlacementName: KnotPlacement { "uniform" => KnotPlacement::Uniform, "free" => KnotPlacement::Free });

/// A key of an object, borrowed from the text where it has no escapes.
#[derive(PartialEq)]
struct Key<'de>(Cow<'de, str>);

impl<'de> Deserialize<'de> for Key<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Text;
        impl<'de> Visitor<'de> for Text {
            type Value = Key<'de>;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a key")
            }

            fn visit_borrowed_str<E: de::Error>(self, v: &'de str) -> std::result::Result<Key<'de>, E> {
                Ok(Key(Cow::Borrowed(v)))
            }

            fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Key<'de>, E> {
                Ok(Key(Cow::Owned(v.to_string())))
            }

            fn visit_string<E: de::Error>(self, v: String) -> std::result::Result<Key<'de>, E> {
                Ok(Key(Cow::Owned(v)))
            }
        }
        deserializer.deserialize_str(Text)
    }
}

/// A step from a unit into one of its values: a key of an object, or a fit
/// of a search's list (counted from 0).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    Key(&'static str),
    Fit(usize),
}

thread_local! {
    /// The steps from the unit being decoded to the value being decoded.
    /// A decode that fails leaves it at the value that failed: the place
    /// its error names.
    static TRAIL: RefCell<Vec<Step>> = const { RefCell::new(Vec::new()) };
}

fn enter(step: Step) {
    TRAIL.with(|t| t.borrow_mut().push(step));
}

fn leave() {
    TRAIL.with(|t| {
        t.borrow_mut().pop();
    });
}

/// A record of the file: an object with these keys, in any order. A key
/// not among them is skipped, as a later minor version may add it, though
/// its value is read as closely as a known one's ([`Scanned`]); a key
/// named twice is an error, whether known or not. `required` must be
/// there; `optional` may be left out (absent is None); `nullable` must be
/// there and may be null (None); `optional_nullable` may be left out
/// (None) or null (Some(None)). Null is refused anywhere else.
macro_rules! record {
    ($(#[$meta:meta])* struct $name:ident { $($field:ident: $kind:ident $ty:ty),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug)]
        struct $name {
            $($field: record!(@type $kind $ty),)*
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
                struct Fields;
                impl<'de> Visitor<'de> for Fields {
                    type Value = $name;

                    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                        f.write_str("an object")
                    }

                    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<$name, A::Error> {
                        $(let mut $field: Option<record!(@value $kind $ty)> = None;)*
                        let mut others: Vec<Key<'de>> = Vec::new();
                        while let Some(key) = map.next_key::<Key<'de>>()? {
                            match key.0.as_ref() {
                                $(stringify!($field) => {
                                    if $field.is_some() {
                                        return Err(de::Error::duplicate_field(stringify!($field)));
                                    }
                                    enter(Step::Key(stringify!($field)));
                                    $field = Some(map.next_value()?);
                                    leave();
                                })*
                                _ => {
                                    if others.contains(&key) {
                                        return Err(de::Error::custom(format_args!("duplicate field `{}`", key.0)));
                                    }
                                    map.next_value::<Scanned>()?;
                                    others.push(key);
                                }
                            }
                        }
                        Ok($name { $($field: record!(@take $kind $field),)* })
                    }
                }
                deserializer.deserialize_map(Fields)
            }
        }
    };
    (@type required $ty:ty) => { $ty };
    (@type optional $ty:ty) => { Option<$ty> };
    (@type nullable $ty:ty) => { Option<$ty> };
    (@type optional_nullable $ty:ty) => { Option<Option<$ty>> };
    (@value required $ty:ty) => { $ty };
    (@value optional $ty:ty) => { $ty };
    (@value nullable $ty:ty) => { Option<$ty> };
    (@value optional_nullable $ty:ty) => { Option<$ty> };
    (@take required $field:ident) => { $field.ok_or_else(|| de::Error::missing_field(stringify!($field)))? };
    (@take optional $field:ident) => { $field };
    (@take nullable $field:ident) => { $field.ok_or_else(|| de::Error::missing_field(stringify!($field)))? };
    (@take optional_nullable $field:ident) => { $field };
}

record! {
    /// Settings as they were set.
    struct SettingsDto {
        optimizer: required OptimizerName,
        degree: required Whole<u32>,
        control_points: required Whole<u32>,
        sections: required Whole<u32>,
        continuity: required Spec,
        per_junction: optional List<Spec>,
        corners: required bool,
        bezier: required bool,
        smoothing: required F64,
        optimize_junctions: required bool,
        parameterization: required ParameterizationName,
        tolerance: optional F64,
        tolerance_metric: required MetricName,
        knots: required PlacementName,
        min_knot_gap: required F64,
    }
}

/// A point given as its two coordinates, `[x, y]`.
#[derive(Debug)]
struct Xy(Vec2);

impl<'de> Deserialize<'de> for Xy {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let List(values) = List::<F64>::deserialize(deserializer)?;
        match values.as_slice() {
            [x, y] => Ok(Xy(Vec2::new(x.0, y.0))),
            _ => Err(de::Error::invalid_length(values.len(), &"two coordinates")),
        }
    }
}

record! {
    /// A junction inserted between points `after` and `after + 1` of the
    /// outline, at a point that is none of them.
    struct InsertedDto {
        after: required Whole<u32>,
        point: required Xy,
    }
}

/// A junction of a cut: on a point (its index), or inserted between two
/// points (an object, [`InsertedDto`]).
#[derive(Debug)]
enum JunctionDto {
    Point(u32),
    Inserted(InsertedDto),
}

impl<'de> Deserialize<'de> for JunctionDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Junction;
        impl<'de> Visitor<'de> for Junction {
            type Value = JunctionDto;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a point index or an inserted junction")
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<JunctionDto, E> {
                u32::try_from(v).map(JunctionDto::Point).map_err(|_| E::invalid_value(Unexpected::Unsigned(v), &u32::RANGE))
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<JunctionDto, E> {
                u32::try_from(v).map(JunctionDto::Point).map_err(|_| E::invalid_value(Unexpected::Signed(v), &u32::RANGE))
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> std::result::Result<JunctionDto, A::Error> {
                InsertedDto::deserialize(de::value::MapAccessDeserializer::new(map)).map(JunctionDto::Inserted)
            }
        }
        deserializer.deserialize_any(Junction)
    }
}

record! {
    /// Where the outline was cut: junctions on point indices or inserted
    /// between two points; corners those on a corner (point indices);
    /// layout the junction of the layout each is, or null for a corner
    /// beside them.
    struct CutDto {
        junctions: required List<JunctionDto>,
        corners: required List<Whole<u32>>,
        layout: optional List<Option<Whole<u32>>>,
    }
}

record! {
    /// A curve: control points per section, knots where not open uniform.
    struct CurveDto {
        degree: required Whole<u32>,
        points: required List<Flat>,
        knots: optional List<List<F64>>,
    }
}

record! {
    /// How a run or fit ended.
    struct OutcomeDto {
        error: required F64,
        iterations: required Whole<u32>,
        evaluations: required Whole<u32>,
        seconds: required F64,
        converged: required bool,
        cancelled: required bool,
        rms_error: optional F64,
        message: optional String,
    }
}

record! {
    /// The loss history, as columns.
    struct HistoryDto {
        error: required List<F64>,
        seconds: required List<F64>,
        iteration: optional List<Whole<u32>>,
    }
}

record! {
    /// The continuity measured at the junctions, as columns; with how
    /// large κ and dκ/ds are there (`curvature`, `curvature_slope`: both,
    /// or neither where not measured).
    struct JunctionsDto {
        gap: required List<F64>,
        tangent_angle_deg: required List<F64>,
        curvature_jump: required List<F64>,
        curvature_slope_jump: required List<F64>,
        curvature: optional List<F64>,
        curvature_slope: optional List<F64>,
    }
}

record! {
    struct FairnessDto {
        version: optional Whole<u32>,
        curvature_extrema: required Whole<u32>,
        inflections: optional Whole<u32>,
        roughness: required F64,
        max_curvature_slope: required F64,
        max_curvature: required F64,
        leading_edge_radius: nullable F64,
        junctions: required JunctionsDto,
    }
}

record! {
    struct ShapeDto {
        max_thickness: required F64,
        max_thickness_x: required F64,
        max_camber: required F64,
        max_camber_x: required F64,
    }
}

record! {
    /// How far the curve runs back on itself between two neighbouring
    /// points, `point` the first of the two.
    struct RunBackDto {
        point: required Whole<u32>,
        distance: required F64,
    }
}

record! {
    /// The measurements of a report; what it echoes of the fit is not
    /// stored.
    struct ReportDto {
        max_deviation: required F64,
        worst_point: optional Whole<u32>,
        rms_deviation: required F64,
        section_max_deviation: required List<F64>,
        run_back: optional_nullable RunBackDto,
        fairness: optional FairnessDto,
        shape: optional_nullable ShapeDto,
    }
}

names!(AlignName: AlignTo { "data" => AlignTo::Data, "curve" => AlignTo::Curve });

fn align_name(to: AlignTo) -> &'static str {
    match to {
        AlignTo::Data => "data",
        AlignTo::Curve => "curve",
    }
}

record! {
    /// The alignment of one run: the chord it is shown on, its nose put on
    /// (0, 0) and its trailing edge on (1, 0), and what chord it is
    /// (absent: its curve's, the one there was before format 4).
    struct TransformDto {
        to: optional AlignName,
        nose: required Xy,
        trailing_edge: required Xy,
    }
}

record! {
    /// A fit a mix was made of: the number of its run (format 4; absent:
    /// not known), its airfoil's name, its weight and its lock (absent:
    /// not locked).
    struct MixSourceDto {
        run: optional Whole<u32>,
        name: required String,
        weight: required F64,
        locked: optional bool,
    }
}

record! {
    /// A run of its own, an item of an airfoil's `runs`; `mix`, the fits
    /// it mixes, only of a mix.
    struct RunDto {
        number: required Whole<u32>,
        date: required String,
        settings: required SettingsDto,
        cut: optional CutDto,
        curve: required CurveDto,
        transform: optional TransformDto,
        mix: optional List<MixSourceDto>,
        outcome: required OutcomeDto,
        history: optional HistoryDto,
        report: optional ReportDto,
    }
}

record! {
    /// A fit of a search: its airfoil, date and cut are the search's.
    struct FitDto {
        number: required Whole<u32>,
        settings: optional SettingsDto,
        curve: required CurveDto,
        transform: optional TransformDto,
        outcome: required OutcomeDto,
        history: optional HistoryDto,
        report: optional ReportDto,
    }
}

record! {
    /// How a search ended, as it measured it.
    struct SearchOutcomeDto {
        met: required bool,
        cancelled: required bool,
        control_points: required Whole<u32>,
        deviation: optional F64,
        max_deviation: required F64,
        fits: required Whole<u32>,
        evaluations: required Whole<u32>,
        seconds: required F64,
        message: optional String,
    }
}

record! {
    /// A tolerance search, an item of an airfoil's `searches`, with its
    /// fits.
    struct SearchDto {
        number: required Whole<u32>,
        date: required String,
        settings: required SettingsDto,
        cut: optional CutDto,
        outcome: required SearchOutcomeDto,
        ended_on: optional Whole<u32>,
        fits: required Fits,
    }
}

record! {
    /// Any object: what a value that must be one is read as, to say why it
    /// is none.
    struct Object {}
}

/// A search's fits, each decoded with its place in the list on the trail,
/// so that an error in one names that fit.
#[derive(Debug)]
struct Fits(Vec<FitDto>);

impl<'de> Deserialize<'de> for Fits {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Items;
        impl<'de> Visitor<'de> for Items {
            type Value = Fits;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a list")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Fits, A::Error> {
                let mut fits = Vec::new();
                loop {
                    enter(Step::Fit(fits.len()));
                    let fit = seq.next_element::<FitDto>()?;
                    leave();
                    match fit {
                        Some(fit) => fits.push(fit),
                        None => return Ok(Fits(fits)),
                    }
                }
            }
        }
        deserializer.deserialize_seq(Items)
    }
}

// ---------------------------------------------------------------------------
// The checks, the reader's and the writer's

/// What is wrong with a unit: the part of it the problem is in (settings,
/// cut, curve, history or report; "" for the unit itself) and the problem.
#[derive(Debug)]
struct Wrong {
    part: &'static str,
    problem: String,
}

impl Wrong {
    fn new(part: &'static str, problem: impl fmt::Display) -> Self {
        Wrong { part, problem: problem.to_string() }
    }

    fn of(part: &'static str) -> impl Fn(String) -> Wrong {
        move |problem| Wrong { part, problem }
    }

    /// The error at the unit's `place`.
    fn at(&self, place: &str) -> Error {
        match self.part {
            "" => places::error(place, &self.problem),
            part => places::error_in(place, part, &self.problem),
        }
    }
}

type Checked<T = ()> = std::result::Result<T, Wrong>;
type Said<T = ()> = std::result::Result<T, String>;

/// A count the head holds: next_run or next_search.
fn check_counter(key: &str, value: u32) -> Said {
    if value < 1 {
        return Err(at_least_one(key, value));
    }
    Ok(())
}

/// An airfoil's points: an outline has two at least.
fn check_points(points: usize) -> Said {
    if points < 2 {
        return Err(crate::i18n::tf("core-json-few-points", &[("key", "points".into())]));
    }
    Ok(())
}

/// Settings as the file holds them, of a fit of an outline of `points`
/// points: counts of 1 at least, no more sections than the outline can be
/// cut into, and what the settings' own checks ask.
fn check_settings(config: &SplineConfig, options: &OptimizationConfig, points: usize) -> Said {
    for (key, value) in [("degree", config.degree), ("control_points", config.num_control_points), ("sections", config.num_sections)] {
        if value < 1 {
            return Err(at_least_one(key, value));
        }
    }
    crate::geometry::check_sections(config.num_sections, points).map_err(|e| e.0)?;
    config.clone().validated().map_err(|e| e.0)?;
    options.clone().validated().map_err(|e| e.0)?;
    Ok(())
}

/// A search's settings: with a tolerance.
fn check_search_settings(config: &SplineConfig, options: &OptimizationConfig, points: usize) -> Said {
    check_settings(config, options, points)?;
    if options.tolerance.is_none() {
        return Err(crate::i18n::t("core-check-no-tolerance"));
    }
    Ok(())
}

/// A cut of an outline of these points for these settings.
fn check_cut(cut: &Cut, points: &[Vec2], config: &SplineConfig) -> Said {
    cut.check(points, config).map_err(|e| e.0)
}

/// The error of a cut without a layout whose junctions are not those of
/// the layout of `sections` sections.
fn not_of_the_layout(junctions: usize, sections: usize) -> String {
    crate::i18n::tf(
        "core-check-not-of-layout",
        &[("junctions", junctions.into()), ("sections", sections.into()), ("layout", (sections - 1).into())],
    )
}

/// The cut of a fit with settings of its own, which is its search's: held
/// to the fit's settings as a run's cut is to the run's. Where the search
/// writes its cut without a layout (it has the junctions of the layout of
/// `search_sections` sections), the fit's settings have as many sections.
fn check_fit_cut(cut: &Cut, points: &[Vec2], config: &SplineConfig, search_sections: usize) -> Said {
    if of_now(cut, search_sections) && cut.seams.len() + 1 != config.num_sections {
        return Err(not_of_the_layout(cut.seams.len(), config.num_sections));
    }
    check_cut(cut, points, config)
}

/// The sections a curve on a cut has: one more than its junctions. A curve
/// whose cut is not known (only an import makes one) has as many as it
/// has: the import keeps it as the older file held it, whatever its
/// settings would cut now.
fn sections_of(cut: Option<&Cut>) -> Option<usize> {
    cut.map(|c| c.junctions.len() + 1)
}

/// A curve of the degree of its settings where they are its own, of the
/// `sections` its cut makes where it has one, and each section a curve of
/// its knots.
fn check_curve(result: &FitResult, settings_degree: Option<usize>, sections: Option<usize>) -> Said {
    if result.degree < 1 {
        return Err(at_least_one("degree", result.degree));
    }
    if let Some(degree) = settings_degree.filter(|&d| d != result.degree) {
        return Err(crate::i18n::tf("core-check-curve-degree", &[("degree", result.degree.into()), ("settings", degree.into())]));
    }
    let has = result.section_control_points.len();
    if let Some(sections) = sections.filter(|&n| n != has) {
        return Err(crate::i18n::tf("core-check-curve-sections", &[("has", has.into()), ("sections", sections.into())]));
    }
    result.check().map_err(|e| e.0)
}

/// A report of a curve of `sections` sections on an outline of `points`
/// points: a deviation per section, the continuity measured at each
/// junction, and its worst point and the point it runs back after two of
/// the outline's.
pub(super) fn check_report(report: &Report, sections: usize, points: usize) -> Said {
    let has = report.section_max_deviation.len();
    if has != sections {
        return Err(crate::i18n::tf(
            "core-check-values-sections",
            &[("key", "section_max_deviation".into()), ("has", has.into()), ("sections", sections.into())],
        ));
    }
    if let Some(fairness) = &report.fairness {
        let (has, junctions) = (fairness.junctions.len(), sections - 1);
        if has != junctions {
            return Err(crate::i18n::tf(
                "core-check-values-junctions",
                &[("key", "fairness.junctions".into()), ("has", has.into()), ("junctions", junctions.into())],
            ));
        }
    }
    check_report_points(report.worst_point, report.run_back, points)
}

/// The points a report names, that of its largest deviation and the one
/// its curve runs back after: indices among the outline's `points` points.
fn check_report_points(worst: Option<usize>, run_back: Option<Option<(usize, f64)>>, points: usize) -> Said {
    for (key, point) in [("worst_point", worst), ("run_back.point", run_back.flatten().map(|(i, _)| i))] {
        if let Some(i) = point.filter(|&i| i >= points) {
            return Err(crate::i18n::tf("core-check-report-point", &[("key", key.into()), ("point", i.into()), ("points", points.into())]));
        }
    }
    Ok(())
}

/// A mix's sources whose run the project does not hold read as sources
/// of a run not known: the run was deleted before the file was saved (a
/// number is never given again, so it names no other run), which is no
/// error. `project.runs` are in order of their numbers.
fn forget_gone_sources(project: &mut ProjectFile) {
    let held = |runs: &[Arc<Run>], n: u32| runs.binary_search_by_key(&n, |r| r.number).is_ok();
    for i in 0..project.runs.len() {
        let gone = |s: &MixSource| s.run.is_some_and(|n| !held(&project.runs, n));
        if !project.runs[i].mix.as_deref().is_some_and(|m| m.iter().any(gone)) {
            continue;
        }
        let sources: Vec<MixSource> = project.runs[i]
            .mix
            .iter()
            .flatten()
            .map(|s| MixSource { run: s.run.filter(|&n| held(&project.runs, n)), ..s.clone() })
            .collect();
        Arc::make_mut(&mut project.runs[i]).mix = Some(sources);
    }
}

/// A number below the counter that gives the next one.
fn check_below(number: u32, counter: u32, key: &str) -> Checked {
    if number >= counter {
        return Err(Wrong::new("", crate::i18n::tf("core-check-number-below", &[("number", number.into()), ("key", key.into())])));
    }
    Ok(())
}

/// "'degree' must be at least 1, got 0".
fn at_least_one<'a>(key: &str, value: impl Into<crate::i18n::FluentValue<'a>>) -> String {
    crate::i18n::tf("core-check-at-least-one", &[("key", key.into()), ("value", value.into())])
}

/// The numbers of the runs and searches so far: each is unique.
#[derive(Default)]
struct Numbers {
    runs: HashSet<u32>,
    searches: HashSet<u32>,
}

impl Numbers {
    fn run(&mut self, number: u32) -> Checked {
        if number < 1 {
            return Err(Wrong::new("", at_least_one("number", number)));
        }
        if !self.runs.insert(number) {
            return Err(Wrong::new("", crate::i18n::tf("core-check-run-number-taken", &[("number", number.into())])));
        }
        Ok(())
    }

    fn search(&mut self, number: u32) -> Checked {
        if number < 1 {
            return Err(Wrong::new("", at_least_one("number", number)));
        }
        if !self.searches.insert(number) {
            return Err(Wrong::new("", crate::i18n::tf("core-check-search-number-taken", &[("number", number.into())])));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Reading

/// Why a value did not decode.
enum Failure {
    /// The text is not JSON there: the whole error, said.
    Syntax(Error),
    /// The value is not what the file holds there: what serde says, and
    /// the steps to it from the unit.
    Data(String, Vec<Step>),
}

/// What serde says is wrong, without where.
fn problem(e: &serde_json::Error) -> String {
    let said = e.to_string();
    let at = format!(" at line {} column {}", e.line(), e.column());
    super::said::serde_text(said.strip_suffix(&at).unwrap_or(&said))
}

/// The error of a value at `place` that did not decode, named by the keys
/// that lead to it: `keys` to the unit's value, then the trail.
fn failure(failure: Failure, place: &str, keys: &[&str]) -> Error {
    match failure {
        Failure::Syntax(e) => e,
        Failure::Data(problem, trail) => {
            let mut path: Vec<&str> = keys.to_vec();
            path.extend(trail.iter().filter_map(|s| match s {
                Step::Key(key) => Some(*key),
                Step::Fit(_) => None,
            }));
            match path.is_empty() {
                true => places::error(place, &problem),
                false => places::error_in(place, &path.join("."), &problem),
            }
        }
    }
}

/// The place of a run, search or fit: by its number, else (a record that
/// did not decode as far as its number) by its place in its list ("2nd
/// run").
fn item_place(within: &str, kind: Nth, number: Option<u32>, nth: usize) -> String {
    let item = match (number, kind) {
        (Some(number), Nth::Run) => places::run(number),
        (Some(number), Nth::Search) => places::search(number),
        (Some(number), Nth::Fit) => places::fit(number),
        (None, kind) => places::nth(kind, nth),
    };
    places::within(within, &item)
}

/// The members of the object that begins `bytes`, as far as they can be
/// told apart: each key with the range of its value.
fn members_of(bytes: &[u8]) -> Vec<(String, usize, usize)> {
    let mut members = Vec::new();
    let mut i = skip_space(bytes, 0);
    if bytes.get(i) != Some(&b'{') {
        return members;
    }
    i += 1;
    loop {
        i = skip_space(bytes, i);
        let Some(key_end) = value_end(bytes, i).filter(|_| bytes.get(i) == Some(&b'"')) else { break };
        let Ok(key) = serde_json::from_slice::<String>(&bytes[i..key_end]) else { break };
        let colon = skip_space(bytes, key_end);
        if bytes.get(colon) != Some(&b':') {
            break;
        }
        let start = skip_space(bytes, colon + 1);
        let Some(end) = value_end(bytes, start) else { break };
        members.push((key, start, end));
        i = skip_space(bytes, end);
        if bytes.get(i) != Some(&b',') {
            break;
        }
        i += 1;
    }
    members
}

/// The ranges of the items of the list that begins `bytes`, as far as they
/// can be told apart.
fn items_of(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut items = Vec::new();
    let mut i = skip_space(bytes, 0);
    if bytes.get(i) != Some(&b'[') {
        return items;
    }
    i += 1;
    loop {
        i = skip_space(bytes, i);
        let Some(end) = value_end(bytes, i) else { break };
        items.push((i, end));
        i = skip_space(bytes, end);
        if bytes.get(i) != Some(&b',') {
            break;
        }
        i += 1;
    }
    items
}

/// The number of a run, search or fit whose record did not decode, if it
/// holds one that reads.
fn number_in(record: &[u8]) -> Option<u32> {
    let (_, start, end) = members_of(record).into_iter().find(|(key, ..)| key == "number")?;
    serde_json::from_slice::<u32>(&record[start..end]).ok()
}

/// The number of the fit at `nth` (from 0) of a search's record.
fn fit_number(search: &[u8], nth: usize) -> Option<u32> {
    let (_, start, end) = members_of(search).into_iter().find(|(key, ..)| key == "fits")?;
    let fits = &search[start..end];
    let &(start, end) = items_of(fits).get(nth)?;
    number_in(&fits[start..end])
}

/// Any value, read and dropped. Its numbers and strings are parsed as a
/// record's are, where serde's `IgnoredAny` only steps over them, so that a
/// number too large for a float, or a lone half of a surrogate pair, is
/// refused in a value the reader skips as it is in one it keeps, and in
/// the whole text.
struct Scanned;

impl<'de> Deserialize<'de> for Scanned {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Any;
        impl<'de> Visitor<'de> for Any {
            type Value = Scanned;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a value")
            }

            fn visit_bool<E>(self, _: bool) -> std::result::Result<Scanned, E> {
                Ok(Scanned)
            }

            fn visit_i64<E>(self, _: i64) -> std::result::Result<Scanned, E> {
                Ok(Scanned)
            }

            fn visit_u64<E>(self, _: u64) -> std::result::Result<Scanned, E> {
                Ok(Scanned)
            }

            fn visit_f64<E>(self, _: f64) -> std::result::Result<Scanned, E> {
                Ok(Scanned)
            }

            fn visit_str<E>(self, _: &str) -> std::result::Result<Scanned, E> {
                Ok(Scanned)
            }

            fn visit_unit<E>(self) -> std::result::Result<Scanned, E> {
                Ok(Scanned)
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Scanned, A::Error> {
                while seq.next_element::<Scanned>()?.is_some() {}
                Ok(Scanned)
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Scanned, A::Error> {
                while map.next_entry::<Scanned, Scanned>()?.is_some() {}
                Ok(Scanned)
            }
        }
        deserializer.deserialize_any(Any)
    }
}

/// Settings of the file, of a fit of an outline of `points` points,
/// checked.
fn settings_of(s: SettingsDto, points: usize) -> Said<(SplineConfig, OptimizationConfig)> {
    let listed: Option<Vec<Junction>> = s.per_junction.map(|List(specs)| specs.into_iter().map(|Spec(s)| s).collect());
    let config = SplineConfig {
        degree: s.degree.0 as usize,
        num_control_points: s.control_points.0 as usize,
        num_sections: s.sections.0 as usize,
        continuity: s.continuity.0,
        junction_continuity: listed.clone().unwrap_or_default(),
        bezier: s.bezier,
        split_at_corners: s.corners,
    };
    let options = OptimizationConfig {
        optimizer: s.optimizer.0,
        optimize_le_position: s.optimize_junctions,
        smoothing_weight: s.smoothing.0,
        parameterization: s.parameterization.0,
        tolerance: s.tolerance.map(|t| t.0),
        tolerance_metric: s.tolerance_metric.0,
        knot_placement: s.knots.0,
        min_knot_gap: s.min_knot_gap.0,
    };
    check_settings(&config, &options, points)?;
    // A list is one entry per junction; the settings keep an empty one as
    // none, so it is said here.
    let sections = config.num_sections;
    if listed.is_some_and(|l| l.is_empty()) && sections > 1 {
        return Err(crate::i18n::tf(
            "core-settings-continuity-entries",
            &[("sections", sections.into()), ("junctions", (sections - 1).into()), ("entries", 0.into())],
        ));
    }
    Ok((config, options))
}

/// A cut of the file, checked against its settings and an outline of
/// these points.
fn cut_of(c: CutDto, config: &SplineConfig, points: &[Vec2]) -> Said<Cut> {
    let junctions: Vec<Place> = c
        .junctions
        .0
        .iter()
        .map(|j| match j {
            JunctionDto::Point(i) => Place::Point(*i as usize),
            JunctionDto::Inserted(at) => Place::Inserted { after: at.after.0 as usize, point: at.point.0 },
        })
        .collect();
    let corners: Vec<usize> = c.corners.0.iter().map(|j| j.0 as usize).collect();
    let layout: Vec<Option<usize>> = match c.layout {
        Some(List(layout)) => {
            if layout.len() != junctions.len() {
                return Err(crate::i18n::tf(
                    "core-check-layout-entries",
                    &[("junctions", junctions.len().into()), ("entries", layout.len().into())],
                ));
            }
            layout.into_iter().map(|k| k.map(|k| k.0 as usize)).collect()
        }
        // Without a layout, the junctions are those of the layout, in order.
        None => {
            if junctions.len() + 1 != config.num_sections {
                return Err(not_of_the_layout(junctions.len(), config.num_sections));
            }
            (0..junctions.len()).map(Some).collect()
        }
    };
    for (k, &corner) in corners.iter().enumerate() {
        if k > 0 && corner <= corners[k - 1] {
            return Err(crate::i18n::t("core-check-corners-increasing"));
        }
        if !junctions.contains(&Place::Point(corner)) {
            return Err(crate::i18n::tf("core-check-corner-junction", &[("corner", corner.into())]));
        }
    }
    let corner = |j: &Place| matches!(j, Place::Point(i) if corners.contains(i));
    let seams = junctions.iter().zip(layout).map(|(j, layout)| Seam { corner: corner(j), layout }).collect();
    let cut = Cut { junctions, seams };
    check_cut(&cut, points, config)?;
    Ok(cut)
}

/// The curve and outcome of a run or fit. Knots left out are open uniform,
/// as they are written exactly then; a section that has none is no curve,
/// which [`check_curve`] says.
fn result_of(curve: CurveDto, outcome: OutcomeDto) -> FitResult {
    let degree = curve.degree.0 as usize;
    let section_control_points: Vec<Vec<Vec2>> = curve.points.0.into_iter().map(|Flat(points)| points).collect();
    let section_knots = match curve.knots {
        Some(List(knots)) => knots.into_iter().map(|List(k)| k.into_iter().map(|x| x.0).collect()).collect(),
        None => section_control_points.iter().map(|p| bspline_varpro::open_uniform_knots(degree, p.len()).unwrap_or_default()).collect(),
    };
    FitResult {
        section_control_points,
        degree,
        final_error: outcome.error.0,
        num_iterations: outcome.iterations.0 as usize,
        num_evaluations: outcome.evaluations.0 as usize,
        elapsed_seconds: outcome.seconds.0,
        converged: outcome.converged,
        cancelled: outcome.cancelled,
        section_knots,
        report: None,
        rms_error: outcome.rms_error.map_or(outcome.error.0, |r| r.0),
        message: outcome.message.unwrap_or_default(),
    }
}

/// A loss history of the file: its lists equally long.
fn history_of(h: HistoryDto) -> Said<Vec<IterationRecord>> {
    let n = h.error.0.len();
    if h.seconds.0.len() != n {
        return Err(crate::i18n::tf(
            "core-check-history-lengths",
            &[("key", "seconds".into()), ("has", h.seconds.0.len().into()), ("errors", n.into())],
        ));
    }
    if let Some(List(iteration)) = &h.iteration {
        if iteration.len() != n {
            return Err(crate::i18n::tf(
                "core-check-history-lengths",
                &[("key", "iteration".into()), ("has", iteration.len().into()), ("errors", n.into())],
            ));
        }
    }
    Ok((0..n)
        .map(|i| IterationRecord {
            iteration: h.iteration.as_ref().map_or(i + 1, |List(it)| it[i].0 as usize),
            error: h.error.0[i].0,
            elapsed_seconds: h.seconds.0[i].0,
        })
        .collect())
}

/// A report of the file on `result`, a curve of an outline of `points`
/// points, with what it echoes of the fit filled in as fitting fills it.
fn report_of(r: ReportDto, result: &FitResult, points: usize, outline: &Outline, options: &OptimizationConfig) -> Said<Report> {
    let sections = result.section_control_points.len();
    let has = r.section_max_deviation.0.len();
    if has != sections {
        return Err(crate::i18n::tf(
            "core-check-values-sections",
            &[("key", "section_max_deviation".into()), ("has", has.into()), ("sections", sections.into())],
        ));
    }
    let fairness = match r.fairness {
        None => None,
        Some(f) => {
            let j = f.junctions;
            let junctions = sections - 1;
            let sizes = match (&j.curvature, &j.curvature_slope) {
                (Some(k), Some(s)) => Some((k, s)),
                (None, None) => None,
                (Some(_), None) => {
                    return Err(crate::i18n::tf(
                        "core-check-comes-without",
                        &[("key", "fairness.junctions.curvature".into()), ("other", "curvature_slope".into())],
                    ))
                }
                (None, Some(_)) => {
                    return Err(crate::i18n::tf(
                        "core-check-comes-without",
                        &[("key", "fairness.junctions.curvature_slope".into()), ("other", "curvature".into())],
                    ))
                }
            };
            let columns = [("gap", &j.gap), ("tangent_angle_deg", &j.tangent_angle_deg), ("curvature_jump", &j.curvature_jump), ("curvature_slope_jump", &j.curvature_slope_jump)];
            let size_columns = sizes.map(|(k, s)| [("curvature", k), ("curvature_slope", s)]);
            for (name, list) in columns.into_iter().chain(size_columns.into_iter().flatten()) {
                if list.0.len() != junctions {
                    return Err(crate::i18n::tf(
                        "core-check-values-junctions",
                        &[("key", format!("fairness.junctions.{name}").into()), ("has", list.0.len().into()), ("junctions", junctions.into())],
                    ));
                }
            }
            Some(FairnessReport {
                version: f.version.map_or(1, |v| v.0),
                curvature_extrema: f.curvature_extrema.0 as usize,
                inflections: f.inflections.map(|n| n.0 as usize),
                roughness: f.roughness.0,
                max_curvature_slope: f.max_curvature_slope.0,
                max_curvature: f.max_curvature.0,
                junctions: (0..junctions)
                    .map(|i| JunctionReport {
                        gap: j.gap.0[i].0,
                        tangent_angle_deg: j.tangent_angle_deg.0[i].0,
                        curvature_jump: j.curvature_jump.0[i].0,
                        curvature_slope_jump: j.curvature_slope_jump.0[i].0,
                        size: sizes.map(|(k, s)| JunctionSize { curvature: k.0[i].0, curvature_slope: s.0[i].0 }),
                    })
                    .collect(),
                leading_edge_radius: f.leading_edge_radius.map(|r| r.0),
            })
        }
    };
    let worst_point = r.worst_point.map(|i| i.0 as usize);
    // Absent: never measured; null: measured, and the curve runs forward.
    let run_back = r.run_back.map(|b| b.map(|b| (b.point.0 as usize, b.distance.0)));
    check_report_points(worst_point, run_back, points)?;
    // Absent: never measured (the window measures it when shown); null:
    // measured, and not an airfoil.
    let shape_measured = r.shape.is_some();
    let mut report = Report {
        max_deviation: r.max_deviation.0,
        worst_point,
        rms_deviation: r.rms_deviation.0,
        section_max_deviation: r.section_max_deviation.0.into_iter().map(|d| d.0).collect(),
        run_back,
        control_points: 0,
        section_control_points: vec![],
        section_interior_knots: vec![],
        degree: 0,
        tolerance: None,
        tolerance_metric: ToleranceMetric::default(),
        precision_floor: None,
        fairness,
        shape: r.shape.flatten().map(|s| ShapeReport {
            max_thickness: s.max_thickness.0,
            max_thickness_x: s.max_thickness_x.0,
            max_camber: s.max_camber.0,
            max_camber_x: s.max_camber_x.0,
        }),
        shape_measured,
    };
    report.echo(result, Some(outline.precision), outline.chord_frame().length, options.tolerance, options.tolerance_metric);
    Ok(report)
}

/// A run's transform: two finite points that are not one.
fn transform_of(t: TransformDto) -> Said<Transform> {
    let chord = Chord { leading: t.nose.0, trailing: t.trailing_edge.0 };
    check_transform(&chord)?;
    Ok(Transform { to: t.to.map_or(AlignTo::Curve, |a| a.0), chord })
}

fn check_transform(chord: &Chord) -> Said {
    let finite = |p: Vec2| p.x.is_finite() && p.y.is_finite();
    if !(finite(chord.leading) && finite(chord.trailing)) {
        return Err(crate::i18n::t("core-check-transform-finite"));
    }
    if !(chord.length() > 0.0 && chord.length().is_finite()) {
        return Err(crate::i18n::t("core-check-transform-one-point"));
    }
    Ok(())
}

/// What mix run `number` was made of: at least one airfoil, weights that
/// are weights ([`crate::mixing::check_sources`]), and none of its own
/// run ([`check_mix`]). A run named that the file does not hold is known
/// only at the end ([`ProjectReader::finish`]).
fn mix_of(sources: List<MixSourceDto>, number: u32) -> Said<Vec<MixSource>> {
    let sources: Vec<MixSource> = sources
        .0
        .into_iter()
        .map(|s| MixSource { run: s.run.map(|n| n.0), name: one_line(&s.name), weight: s.weight.0, locked: s.locked.unwrap_or(false) })
        .collect();
    check_mix(&sources, number)?;
    Ok(sources)
}

/// The reader's and the writer's check of what mix run `number` was made
/// of: [`crate::mixing::check_sources`], and no source its own run.
fn check_mix(sources: &[MixSource], number: u32) -> Said {
    crate::mixing::check_sources(sources).map_err(|e| e.0)?;
    if sources.iter().any(|s| s.run == Some(number)) {
        return Err(crate::i18n::t("core-check-mix-of-itself"));
    }
    Ok(())
}

/// A run of its own of the file on `airfoil`, checked.
fn run_of(dto: RunDto, airfoil: &ProjectAirfoil, numbers: &mut Numbers) -> Checked<Run> {
    let number = dto.number.0;
    numbers.run(number)?;
    let points = airfoil.outline.coordinates.len();
    let (spline_config, optimization_config) = settings_of(dto.settings, points).map_err(Wrong::of("settings"))?;
    let cut = dto.cut.map(|c| cut_of(c, &spline_config, &airfoil.outline.coordinates)).transpose().map_err(Wrong::of("cut"))?;
    let mut result = result_of(dto.curve, dto.outcome);
    check_curve(&result, Some(spline_config.degree), sections_of(cut.as_ref())).map_err(Wrong::of("curve"))?;
    let transform = dto.transform.map(transform_of).transpose().map_err(Wrong::of("transform"))?;
    let mix = dto.mix.map(|m| mix_of(m, number)).transpose().map_err(Wrong::of("mix"))?;
    let loss_history = dto.history.map(history_of).transpose().map_err(Wrong::of("history"))?.unwrap_or_default();
    result.report = dto
        .report
        .map(|r| report_of(r, &result, points, &airfoil.outline, &optimization_config))
        .transpose()
        .map_err(Wrong::of("report"))?;
    Ok(Run {
        number,
        airfoil: airfoil.key,
        search: None,
        timestamp: dto.date,
        spline_config,
        optimization_config,
        cut,
        result,
        loss_history,
        transform,
        mix,
    })
}

/// A fit of the file of `search`, checked: with the search's cut, which
/// settings of its own must suit as a run's settings suit its cut, of the
/// cut's section count, and with the settings the search gives it where it
/// has none of its own.
fn fit_of(dto: FitDto, search: &Search, airfoil: &ProjectAirfoil, numbers: &mut Numbers) -> Checked<Run> {
    let number = dto.number.0;
    numbers.run(number)?;
    let points = airfoil.outline.coordinates.len();
    let own = dto.settings.map(|s| settings_of(s, points)).transpose().map_err(Wrong::of("settings"))?;
    if let (Some((config, _)), Some(cut)) = (&own, &search.cut) {
        check_fit_cut(cut, &airfoil.outline.coordinates, config, search.spline_config.num_sections).map_err(Wrong::of("cut"))?;
    }
    let mut result = result_of(dto.curve, dto.outcome);
    check_curve(&result, own.as_ref().map(|s| s.0.degree), sections_of(search.cut.as_ref())).map_err(Wrong::of("curve"))?;
    let (spline_config, optimization_config) = own.unwrap_or_else(|| search.derived_fit_settings(&result));
    let transform = dto.transform.map(transform_of).transpose().map_err(Wrong::of("transform"))?;
    let loss_history = dto.history.map(history_of).transpose().map_err(Wrong::of("history"))?.unwrap_or_default();
    // Measured with its search's tolerance, as a search measures its fits.
    result.report = dto
        .report
        .map(|r| report_of(r, &result, points, &airfoil.outline, &search.optimization_config))
        .transpose()
        .map_err(Wrong::of("report"))?;
    Ok(Run {
        number,
        airfoil: airfoil.key,
        search: Some(search.number),
        timestamp: search.timestamp.clone(),
        spline_config,
        optimization_config,
        cut: search.cut.clone(),
        result,
        loss_history,
        transform,
        mix: None,
    })
}

/// A search of the file on `airfoil` with its fits, checked; errors are
/// placed at `place`, the search's, or at the fit.
fn search_of(dto: SearchDto, airfoil: &ProjectAirfoil, numbers: &mut Numbers, place: &str) -> Result<(Search, Vec<Run>)> {
    let number = dto.number.0;
    numbers.search(number).map_err(|w| w.at(place))?;
    let points = airfoil.outline.coordinates.len();
    let (spline_config, optimization_config) = settings_of(dto.settings, points)
        .and_then(|(config, options)| check_search_settings(&config, &options, points).map(|()| (config, options)))
        .map_err(|p| Wrong::new("settings", p).at(place))?;
    let cut = dto.cut.map(|c| cut_of(c, &spline_config, &airfoil.outline.coordinates)).transpose().map_err(|p| Wrong::new("cut", p).at(place))?;
    if dto.fits.0.is_empty() {
        return Err(Wrong::new("", crate::i18n::t("core-check-no-fits")).at(place));
    }
    let o = dto.outcome;
    let search = Search {
        number,
        airfoil: airfoil.key,
        timestamp: dto.date,
        spline_config,
        optimization_config,
        cut,
        outcome: SearchOutcomeStored {
            control_points: o.control_points.0 as usize,
            max_deviation: o.max_deviation.0,
            deviation: o.deviation.map(|d| d.0),
            met: o.met,
            cancelled: o.cancelled,
            fits: o.fits.0 as usize,
            evaluations: o.evaluations.0 as usize,
            seconds: o.seconds.0,
            message: o.message.unwrap_or_default(),
        },
        ended_on: dto.ended_on.map(|n| n.0),
    };
    let mut fits = Vec::with_capacity(dto.fits.0.len());
    for fit in dto.fits.0 {
        let fit_place = places::within(place, &places::fit(fit.number.0));
        fits.push(fit_of(fit, &search, airfoil, numbers).map_err(|w| w.at(&fit_place))?);
    }
    check_ended_on(&search, fits.iter()).map_err(|w| w.at(place))?;
    Ok((search, fits))
}

/// A search ended on one of its own fits, if on one it still has.
fn check_ended_on<'a>(search: &Search, mut fits: impl Iterator<Item = &'a Run>) -> Checked {
    match search.ended_on {
        Some(ended_on) if !fits.any(|f| f.number == ended_on) => Err(Wrong::new("", crate::i18n::t("core-check-ended-on"))),
        _ => Ok(()),
    }
}

/// How many lists and objects may be open at once in a file, counting the
/// file's own: serde_json refuses the 128th. The reader decodes each unit
/// from its own slice, where serde counts from 0 again, so it holds a unit
/// to what the lists and objects around it leave.
const DEEPEST: usize = 127;

/// The end of the JSON value that begins at `start`, as [`value_end`] finds
/// it, and how many lists and objects are open at once in it at most (0 for
/// a string, a number or a word).
fn scan(bytes: &[u8], start: usize) -> Option<(usize, usize)> {
    if !matches!(bytes.get(start), Some(b'{' | b'[')) {
        return value_end(bytes, start).map(|end| (end, 0));
    }
    let (mut i, mut depth, mut deepest) = (start, 0usize, 0usize);
    loop {
        match *bytes.get(i)? {
            b'"' => {
                i = value_end(bytes, i)?;
                continue;
            }
            b'{' | b'[' => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            b'}' | b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some((i + 1, deepest));
                }
            }
            _ => {}
        }
        i += 1;
    }
}

/// Where a [`ProjectReader`] is in its text.
#[derive(Debug, Clone, Copy, PartialEq)]
enum At {
    /// Before a member of the file (after its first) or its closing brace.
    Head,
    /// Before an airfoil of the list or its closing bracket, after `count`.
    Airfoils { count: usize },
    /// Before a member of an airfoil or its closing brace.
    Airfoil { first: bool },
    /// Before a run or search of an airfoil's list or its closing bracket,
    /// after `count`.
    Items { searches: bool, count: usize },
    /// After the file's closing brace.
    End,
    Done,
}

/// The members of the file's head, as they come.
#[derive(Default)]
struct Head {
    seen: Vec<String>,
    created: Option<String>,
    saved: Option<String>,
    app: Option<String>,
    platform: Option<String>,
    next_run: Option<u32>,
    next_search: Option<u32>,
}

/// An airfoil being read: the members of its head as they come.
struct AirfoilRead {
    /// Its place in the list, from 1: also its key.
    index: usize,
    seen: Vec<String>,
    name: Option<String>,
    file: Option<String>,
    decimals: Option<i32>,
    points: Option<Vec<Vec2>>,
    /// What it is aligned to (absent: as read).
    align: Option<AlignTo>,
    /// Its head is read, and it is the project's last airfoil.
    added: bool,
}

impl AirfoilRead {
    /// The first member of its head it does not have yet.
    fn missing(&self) -> Option<&'static str> {
        [("name", self.name.is_some()), ("file", self.file.is_some()), ("decimals", self.decimals.is_some()), ("points", self.points.is_some())]
            .into_iter()
            .find(|(_, has)| !has)
            .map(|(key, _)| key)
    }
}

/// Reads a project file of format 3 or 4 in steps, so that a window can show
/// how far the reading is and can give it up. A step ([`Self::advance`])
/// reads one unit: a member of the head, a member of an airfoil's head, a
/// run, or a search with its fits. Each unit is checked as it is read, and
/// the first error, in the order of the file, is the reading's. Within a
/// unit, which is decoded whole before it is checked, a value of the wrong
/// type comes first wherever it is; then the checks of its number,
/// settings, cut, curve, transform, mix, history and report, in that order.
/// A syntax error is serde's for the whole text, with its line and column
/// there.
pub struct ProjectReader {
    text: Vec<u8>,
    pos: usize,
    at: At,
    head: Head,
    airfoil: Option<AirfoilRead>,
    project: ProjectFile,
    numbers: Numbers,
    failed: Option<Error>,
}

impl ProjectReader {
    /// The reader of `text`, whose first member, format_version, has its
    /// value at `start..end`.
    fn new(text: Vec<u8>, start: usize, end: usize) -> Self {
        let project = ProjectFile {
            created: String::new(),
            saved: String::new(),
            app: String::new(),
            platform: String::new(),
            read_version: None,
            next_run: 0,
            next_search: 0,
            airfoils: vec![],
            runs: vec![],
            searches: vec![],
            next_key: 1,
        };
        let mut reader = ProjectReader {
            text,
            pos: end,
            at: At::Head,
            head: Head { seen: vec!["format_version".into()], ..Head::default() },
            airfoil: None,
            project,
            numbers: Numbers::default(),
            failed: None,
        };
        match reader.decode::<Version>(start, end) {
            Ok(Version(version)) => reader.project.read_version = Some(version),
            Err(f) => reader.fail(failure(f, &crate::i18n::t("core-place-head"), &["format_version"])),
        }
        reader
    }

    /// The share of the text that is read, 0 to 1.
    pub fn progress(&self) -> f32 {
        if self.text.is_empty() {
            1.0
        } else {
            (self.pos as f64 / self.text.len() as f64) as f32
        }
    }

    /// Reads on by one unit; false when the text is read, or an error was
    /// found.
    pub fn advance(&mut self) -> bool {
        while self.at != At::Done {
            match self.step() {
                Ok(true) => return true,
                Ok(false) => {}
                Err(e) => self.fail(e),
            }
        }
        false
    }

    /// Reads the whole text and makes the project of it.
    pub fn read(self) -> Result<LoadedProject> {
        self.finish()
    }

    /// The project of the text. Errors name the place that is wrong.
    pub fn finish(mut self) -> Result<LoadedProject> {
        while self.advance() {}
        if let Some(e) = self.failed.take() {
            return Err(e);
        }
        // The head may give the counters after the runs and searches, so
        // the numbers are held to them at the end, in the order they came.
        for run in &self.project.runs {
            check_below(run.number, self.project.next_run, "next_run").map_err(|w| w.at(&self.run_place(run)))?;
        }
        for search in &self.project.searches {
            let place = self.item_of(search.airfoil, places::search(search.number));
            check_below(search.number, self.project.next_search, "next_search").map_err(|w| w.at(&place))?;
        }
        let mut project = self.project;
        project.runs.sort_by_key(|r| r.number);
        project.searches.sort_by_key(|s| s.number);
        project.next_key = project.airfoils.len() as u32 + 1;
        forget_gone_sources(&mut project);
        Ok(LoadedProject { project, warnings: vec![] })
    }

    fn fail(&mut self, e: Error) {
        self.failed = Some(e);
        self.at = At::Done;
        self.pos = self.text.len();
    }

    fn byte(&self, i: usize) -> Option<u8> {
        self.text.get(i).copied()
    }

    /// Decodes the value at `start..end`.
    fn decode<T: DeserializeOwned>(&self, start: usize, end: usize) -> std::result::Result<T, Failure> {
        TRAIL.with(|t| t.borrow_mut().clear());
        let slice = &self.text[start..end];
        serde_json::from_slice(slice).map_err(|e| match e.classify() {
            Category::Data => Failure::Data(problem(&e), TRAIL.with(|t| t.take())),
            // An object, list or string ends where the scan says, and serde
            // finds what is wrong in it where it would in the whole text,
            // unless it runs out of the slice: an escape \uXXXX reads four
            // bytes, past a quote the scan took for the end. A number or
            // word ends at the first delimiter, which need not be where
            // serde would stop. In both, serde says it as of the whole text
            // ([`Self::not_json`]).
            Category::Syntax if matches!(slice.first(), Some(b'{' | b'[' | b'"')) => Failure::Syntax(self.not_json_at(start, 0, &e)),
            _ => Failure::Syntax(self.not_json()),
        })
    }

    /// The error serde found in a text that holds the text from `start` on
    /// after `skip` bytes of its own (on its first line), with its line and
    /// column in the whole text.
    fn not_json_at(&self, start: usize, skip: usize, e: &serde_json::Error) -> Error {
        let before = &self.text[..start];
        let lines = before.iter().filter(|&&b| b == b'\n').count();
        let line_start = before.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
        let (line, column) = match e.line() {
            0 | 1 => (lines + 1, (start - line_start + e.column()).saturating_sub(skip)),
            line => (lines + line, e.column()),
        };
        let at = crate::i18n::tf("core-serde-at-line", &[("problem", problem(e).into()), ("line", line.into()), ("column", column.into())]);
        Error::new(super::legacy::not_a_project(&at))
    }

    /// The error of a text that is not what the steps take it for where the
    /// reader is: serde's, as it says it of the whole text. All before the
    /// reader is JSON that serde reads as the reader did, so serde is given
    /// only the rest, after a few bytes that open the lists and objects
    /// around the reader and give the item or member before it where there
    /// is one: it then reads on as it would in the whole text, and stops at
    /// the same place with the same words. (Reading the whole text again
    /// would take long in a large file cut off near its end.)
    fn not_json(&self) -> Error {
        // The value given before the reader is null, which nothing after it
        // can run on from as digits can.
        let opened: &[u8] = match self.at {
            At::Head => b"{\"\":null",
            At::Airfoils { count: 0 } => b"{\"\":[",
            At::Airfoils { .. } => b"{\"\":[null",
            At::Airfoil { first: true } => b"{\"\":[{",
            At::Airfoil { first: false } => b"{\"\":[{\"\":null",
            At::Items { count: 0, .. } => b"{\"\":[{\"\":[",
            At::Items { .. } => b"{\"\":[{\"\":[null",
            At::End | At::Done => b"null",
        };
        let rest = &self.text[self.pos.min(self.text.len())..];
        let text = [opened, rest].concat();
        match serde_json::from_slice::<Scanned>(&text) {
            Err(e) => self.not_json_at(self.pos.min(self.text.len()), opened.len(), &e),
            Ok(_) => Error::new(crate::i18n::t("core-project-holds-none")),
        }
    }

    /// How many lists and objects of the file are open where the reader
    /// is: the file's object around a member of its head; also the list of
    /// airfoils and an airfoil around a member of an airfoil; also its list
    /// around a run or a search.
    fn depth(&self) -> usize {
        match self.at {
            At::Head | At::End | At::Done => 1,
            At::Airfoils { .. } => 2,
            At::Airfoil { .. } => 3,
            At::Items { .. } => 4,
        }
    }

    /// The error of a value at `start` that is not the list or object the
    /// file has there.
    fn not_a<T: DeserializeOwned>(&self, start: usize, place: &str, keys: &[&str]) -> Error {
        match value_end(&self.text, start).map(|end| self.decode::<T>(start, end)) {
            Some(Err(f)) => failure(f, place, keys),
            _ => self.not_json(),
        }
    }

    fn expect(&self, i: usize, byte: u8) -> Result<()> {
        match self.byte(i) == Some(byte) {
            true => Ok(()),
            false => Err(self.not_json()),
        }
    }

    /// The end of the value that begins at `start`, which may not open more
    /// lists and objects at once than the whole text may.
    fn end_of(&self, start: usize) -> Result<usize> {
        match scan(&self.text, start) {
            Some((end, deepest)) if self.depth() + deepest <= DEEPEST => Ok(end),
            _ => Err(self.not_json()),
        }
    }

    /// The member that begins at `i` (after a comma, unless it is the
    /// object's first): its key, and where its value begins.
    fn member(&self, i: usize, first: bool) -> Result<(String, usize)> {
        let mut i = i;
        if !first {
            self.expect(i, b',')?;
            i = skip_space(&self.text, i + 1);
        }
        self.expect(i, b'"')?;
        let end = self.end_of(i)?;
        let key = match self.decode::<String>(i, end) {
            Ok(key) => key,
            Err(Failure::Syntax(e)) => return Err(e),
            Err(Failure::Data(..)) => return Err(self.not_json()),
        };
        let colon = skip_space(&self.text, end);
        self.expect(colon, b':')?;
        Ok((key, skip_space(&self.text, colon + 1)))
    }

    /// The place of an item of a whole airfoil: `item` is "run 3" or
    /// "search 2".
    fn item_of(&self, airfoil: AirfoilKey, item: String) -> String {
        let name = self.project.airfoil(airfoil).map_or("", |a| a.outline.display_name());
        places::within(&places::airfoil_named(airfoil.0, name), &item)
    }

    /// The place of a run, or of a fit with its search's.
    fn run_place(&self, run: &Run) -> String {
        match run.search {
            Some(search) => self.item_of(run.airfoil, places::search_fit(search, run.number)),
            None => self.item_of(run.airfoil, places::run(run.number)),
        }
    }

    /// The place of the airfoil being read: by its name once its head is
    /// read.
    fn airfoil_place(&self) -> String {
        match &self.airfoil {
            Some(a) if a.added => places::airfoil_named(a.index, self.project.airfoils[a.index - 1].outline.display_name()),
            Some(a) => places::airfoil(a.index),
            None => places::some_airfoil(),
        }
    }

    /// One step through the text: true when it read a unit.
    fn step(&mut self) -> Result<bool> {
        match self.at {
            At::Head => {
                let i = skip_space(&self.text, self.pos);
                if self.byte(i) == Some(b'}') {
                    self.pos = i + 1;
                    self.end_head()?;
                    self.at = At::End;
                    return Ok(false);
                }
                let (key, start) = self.member(i, false)?;
                self.head_member(key, start)
            }
            At::Airfoils { count } => {
                let mut i = skip_space(&self.text, self.pos);
                if self.byte(i) == Some(b']') {
                    self.pos = i + 1;
                    self.at = At::Head;
                    return Ok(false);
                }
                if count > 0 {
                    self.expect(i, b',')?;
                    i = skip_space(&self.text, i + 1);
                }
                let index = count + 1;
                if self.byte(i) != Some(b'{') {
                    return Err(self.not_a::<Object>(i, &places::airfoil(index), &[]));
                }
                self.airfoil = Some(AirfoilRead {
                    index,
                    seen: vec![],
                    name: None,
                    file: None,
                    decimals: None,
                    points: None,
                    align: None,
                    added: false,
                });
                self.pos = i + 1;
                self.at = At::Airfoil { first: true };
                Ok(false)
            }
            At::Airfoil { first } => {
                let i = skip_space(&self.text, self.pos);
                if self.byte(i) == Some(b'}') {
                    self.pos = i + 1;
                    let index = self.end_airfoil()?;
                    self.at = At::Airfoils { count: index };
                    return Ok(false);
                }
                let (key, start) = self.member(i, first)?;
                let read = self.airfoil_member(key, start)?;
                // Where the reader is stays as it was until the member is
                // read, so that an error in it is said from there.
                if self.at == (At::Airfoil { first }) {
                    self.at = At::Airfoil { first: false };
                }
                Ok(read)
            }
            At::Items { searches, count } => {
                let mut i = skip_space(&self.text, self.pos);
                if self.byte(i) == Some(b']') {
                    self.pos = i + 1;
                    self.at = At::Airfoil { first: false };
                    return Ok(false);
                }
                if count > 0 {
                    self.expect(i, b',')?;
                    i = skip_space(&self.text, i + 1);
                }
                let end = self.end_of(i)?;
                match searches {
                    false => self.read_run(i, end, count + 1)?,
                    true => self.read_search(i, end, count + 1)?,
                }
                self.pos = end;
                self.at = At::Items { searches, count: count + 1 };
                Ok(true)
            }
            At::End => {
                let i = skip_space(&self.text, self.pos);
                if i != self.text.len() {
                    return Err(self.not_json());
                }
                self.pos = i;
                self.at = At::Done;
                Ok(false)
            }
            At::Done => Ok(false),
        }
    }

    /// A member of the head; the airfoils open their list.
    fn head_member(&mut self, key: String, start: usize) -> Result<bool> {
        if self.head.seen.contains(&key) {
            return Err(places::error(
                &crate::i18n::t("core-place-head"),
                &crate::i18n::tf("core-serde-duplicate-field", &[("name", format!("`{key}`").into())]),
            ));
        }
        self.head.seen.push(key.clone());
        if key == "airfoils" {
            if self.byte(start) != Some(b'[') {
                return Err(self.not_a::<List<Scanned>>(start, &crate::i18n::t("core-place-head"), &["airfoils"]));
            }
            self.pos = start + 1;
            self.at = At::Airfoils { count: 0 };
            return Ok(false);
        }
        let end = self.end_of(start)?;
        let head = crate::i18n::t("core-place-head");
        let at = |f| failure(f, &head, &[key.as_str()]);
        let text = |reader: &Self| reader.decode::<String>(start, end).map_err(at);
        let counter = |reader: &Self| -> Result<u32> {
            let Whole(value) = reader.decode::<Whole<u32>>(start, end).map_err(at)?;
            check_counter(&key, value).map_err(|p| places::error(&head, &p))?;
            Ok(value)
        };
        match key.as_str() {
            "created" => self.head.created = Some(text(self)?),
            "saved" => self.head.saved = Some(text(self)?),
            "app" => self.head.app = Some(text(self)?),
            "platform" => self.head.platform = Some(text(self)?),
            "next_run" => self.head.next_run = Some(counter(self)?),
            "next_search" => self.head.next_search = Some(counter(self)?),
            _ => {
                self.decode::<Scanned>(start, end).map_err(at)?;
            }
        }
        self.pos = end;
        Ok(true)
    }

    /// The head is read: it has all its members.
    fn end_head(&mut self) -> Result<()> {
        let head = std::mem::take(&mut self.head);
        let missing = |key: &str| {
            places::error(
                &crate::i18n::t("core-place-head"),
                &crate::i18n::tf("core-serde-missing-field", &[("name", format!("`{key}`").into())]),
            )
        };
        self.project.created = head.created.ok_or_else(|| missing("created"))?;
        self.project.saved = head.saved.ok_or_else(|| missing("saved"))?;
        self.project.app = head.app.ok_or_else(|| missing("app"))?;
        self.project.platform = head.platform.ok_or_else(|| missing("platform"))?;
        self.project.next_run = head.next_run.ok_or_else(|| missing("next_run"))?;
        self.project.next_search = head.next_search.ok_or_else(|| missing("next_search"))?;
        if !head.seen.iter().any(|k| k == "airfoils") {
            return Err(missing("airfoils"));
        }
        Ok(())
    }

    /// A member of an airfoil: of its head, or its runs or searches, which
    /// open their list and must come after the head.
    fn airfoil_member(&mut self, key: String, start: usize) -> Result<bool> {
        let place = self.airfoil_place();
        let mut a = self.airfoil.take().expect("inside an airfoil");
        if a.seen.contains(&key) {
            return Err(places::error(&place, &crate::i18n::tf("core-serde-duplicate-field", &[("name", format!("`{key}`").into())])));
        }
        a.seen.push(key.clone());
        if key == "runs" || key == "searches" {
            if let Some(missing) = a.missing() {
                return Err(places::error(
                    &place,
                    &crate::i18n::tf("core-check-comes-before", &[("missing", missing.into()), ("key", key.as_str().into())]),
                ));
            }
            self.airfoil = Some(a);
            if self.byte(start) != Some(b'[') {
                return Err(self.not_a::<List<Scanned>>(start, &place, &[key.as_str()]));
            }
            self.pos = start + 1;
            self.at = At::Items { searches: key == "searches", count: 0 };
            return Ok(false);
        }
        let end = self.end_of(start)?;
        let at = |f| failure(f, &place, &[key.as_str()]);
        match key.as_str() {
            "name" => a.name = Some(self.decode(start, end).map_err(at)?),
            "file" => a.file = Some(self.decode(start, end).map_err(at)?),
            "decimals" => a.decimals = Some(self.decode::<Whole<i32>>(start, end).map_err(at)?.0),
            "points" => {
                let Flat(points) = self.decode(start, end).map_err(at)?;
                check_points(points.len()).map_err(|p| places::error(&place, &p))?;
                a.points = Some(points);
            }
            "align" => {
                a.align = Some(self.decode::<AlignName>(start, end).map_err(at)?.0);
                // After the rest of its head: the airfoil is there already.
                if let Some(added) = self.project.airfoils.last_mut().filter(|_| a.added) {
                    Arc::make_mut(added).align = a.align;
                }
            }
            _ => {
                self.decode::<Scanned>(start, end).map_err(at)?;
            }
        }
        if !a.added && a.missing().is_none() {
            let outline = Outline {
                coordinates: a.points.take().expect("read"),
                filename: one_line(a.file.as_ref().expect("read")),
                name: one_line(a.name.as_ref().expect("read")),
                precision: a.decimals.expect("read"),
            };
            // Its head is complete: put back what the outline took, so
            // that it stays complete.
            a.points = Some(vec![]);
            a.added = true;
            self.project.airfoils.push(Arc::new(ProjectAirfoil { key: AirfoilKey(a.index as u32), outline, align: a.align }));
        }
        self.airfoil = Some(a);
        self.pos = end;
        Ok(true)
    }

    /// An airfoil is read: it has all its members. Returns its place in
    /// the list.
    fn end_airfoil(&mut self) -> Result<usize> {
        let place = self.airfoil_place();
        let a = self.airfoil.take().expect("inside an airfoil");
        let missing = a.missing().into_iter().chain(["runs", "searches"].into_iter().filter(|k| !a.seen.iter().any(|s| s == k)));
        if let Some(key) = missing.into_iter().next() {
            return Err(places::error(&place, &crate::i18n::tf("core-serde-missing-field", &[("name", format!("`{key}`").into())])));
        }
        Ok(a.index)
    }

    /// The run at `start..end`, the `nth` of its airfoil's list.
    fn read_run(&mut self, start: usize, end: usize, nth: usize) -> Result<()> {
        let at = self.airfoil_place();
        let dto: RunDto = match self.decode(start, end) {
            Ok(dto) => dto,
            Err(f) => {
                let place = item_place(&at, Nth::Run, number_in(&self.text[start..end]), nth);
                return Err(failure(f, &place, &[]));
            }
        };
        let airfoil = self.project.airfoils.last().expect("runs come after their airfoil's head").clone();
        let place = places::within(&at, &places::run(dto.number.0));
        let run = run_of(dto, &airfoil, &mut self.numbers).map_err(|w| w.at(&place))?;
        self.project.runs.push(Arc::new(run));
        Ok(())
    }

    /// The search at `start..end` with its fits, the `nth` of its
    /// airfoil's list.
    fn read_search(&mut self, start: usize, end: usize, nth: usize) -> Result<()> {
        let at = self.airfoil_place();
        let dto: SearchDto = match self.decode(start, end) {
            Ok(dto) => dto,
            Err(f) => {
                let record = &self.text[start..end];
                let place = item_place(&at, Nth::Search, number_in(record), nth);
                // An error in a fit is the fit's.
                if let Failure::Data(problem, trail) = &f {
                    if let [Step::Key("fits"), Step::Fit(k), rest @ ..] = trail.as_slice() {
                        let place = item_place(&place, Nth::Fit, fit_number(record, *k), k + 1);
                        return Err(failure(Failure::Data(problem.clone(), rest.to_vec()), &place, &[]));
                    }
                }
                return Err(failure(f, &place, &[]));
            }
        };
        let airfoil = self.project.airfoils.last().expect("searches come after their airfoil's head").clone();
        let place = places::within(&at, &places::search(dto.number.0));
        let (search, fits) = search_of(dto, &airfoil, &mut self.numbers, &place)?;
        self.project.runs.extend(fits.into_iter().map(Arc::new));
        self.project.searches.push(Arc::new(search));
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Writing

/// Where a writer's bytes go, a chunk at a time: a file being saved (on
/// the desktop [`super::FileSink`], in the browser the app's own), or
/// memory (a `Vec<u8>`). A sink that cannot take a chunk says why, and
/// the save fails with that.
pub trait Sink {
    fn write(&mut self, bytes: &[u8]) -> Result<()>;
}

impl Sink for Vec<u8> {
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.extend_from_slice(bytes);
        Ok(())
    }
}

impl<S: Sink + ?Sized> Sink for Box<S> {
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        (**self).write(bytes)
    }
}

/// A sink lent to the writer, which the lender still has when the writing
/// fails.
impl<S: Sink + ?Sized> Sink for &mut S {
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        (**self).write(bytes)
    }
}

/// Floats as a list.
struct Floats<'a>(&'a [f64]);

impl Serialize for Floats<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for &x in self.0 {
            seq.serialize_element(&F64(x))?;
        }
        seq.end()
    }
}

/// Points as one flat list: x0, y0, x1, y1, ...
struct FlatView<'a>(&'a [Vec2]);

impl Serialize for FlatView<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(2 * self.0.len()))?;
        for p in self.0 {
            seq.serialize_element(&F64(p.x))?;
            seq.serialize_element(&F64(p.y))?;
        }
        seq.end()
    }
}

/// The control points of each section, a flat list each.
struct SectionPoints<'a>(&'a [Vec<Vec2>]);

impl Serialize for SectionPoints<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for points in self.0 {
            seq.serialize_element(&FlatView(points))?;
        }
        seq.end()
    }
}

/// The knots of each section.
struct SectionKnots<'a>(&'a [Vec<f64>]);

impl Serialize for SectionKnots<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for knots in self.0 {
            seq.serialize_element(&Floats(knots))?;
        }
        seq.end()
    }
}

/// A column of a list of records: one float of each.
struct Column<'a, T>(&'a [T], fn(&T) -> f64);

impl<T> Serialize for Column<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for item in self.0 {
            seq.serialize_element(&F64((self.1)(item)))?;
        }
        seq.end()
    }
}

/// The iteration numbers of a loss history.
struct Iterations<'a>(&'a [IterationRecord]);

impl Serialize for Iterations<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for record in self.0 {
            seq.serialize_element(&(record.iteration as u64))?;
        }
        seq.end()
    }
}

/// The junctions of a cut that sit on a corner.
struct Corners<'a>(&'a Cut);

impl Serialize for Corners<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(None)?;
        for (j, seam) in self.0.junctions.iter().zip(&self.0.seams) {
            // A corner is on a point ([`Cut::check`]).
            if let (Place::Point(i), true) = (j, seam.corner) {
                seq.serialize_element(i)?;
            }
        }
        seq.end()
    }
}

/// The junction of the layout each junction of a cut is (null for a corner
/// beside them).
struct Layout<'a>(&'a [Seam]);

impl Serialize for Layout<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for seam in self.0 {
            seq.serialize_element(&seam.layout)?;
        }
        seq.end()
    }
}

#[derive(Serialize)]
struct AirfoilHeadView<'a> {
    name: &'a str,
    file: &'a str,
    decimals: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    align: Option<&'static str>,
    points: FlatView<'a>,
}

#[derive(Serialize)]
struct SettingsView {
    optimizer: &'static str,
    degree: u32,
    control_points: u32,
    sections: u32,
    continuity: Spec,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    per_junction: Vec<Spec>,
    corners: bool,
    bezier: bool,
    smoothing: F64,
    optimize_junctions: bool,
    parameterization: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    tolerance: Option<F64>,
    tolerance_metric: &'static str,
    knots: &'static str,
    min_knot_gap: F64,
}

/// Where the junctions of a cut are: a point index each, or an inserted
/// point `{"after": i, "point": [x, y]}`.
struct Junctions<'a>(&'a [Place]);

#[derive(Serialize)]
struct InsertedView {
    after: usize,
    point: [F64; 2],
}

impl Serialize for Junctions<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for place in self.0 {
            match *place {
                Place::Point(i) => seq.serialize_element(&i)?,
                Place::Inserted { after, point } => seq.serialize_element(&InsertedView { after, point: [F64(point.x), F64(point.y)] })?,
            }
        }
        seq.end()
    }
}

#[derive(Serialize)]
struct CutView<'a> {
    junctions: Junctions<'a>,
    corners: Corners<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    layout: Option<Layout<'a>>,
}

#[derive(Serialize)]
struct CurveView<'a> {
    degree: u32,
    points: SectionPoints<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    knots: Option<SectionKnots<'a>>,
}

#[derive(Serialize)]
struct OutcomeView<'a> {
    error: F64,
    iterations: u32,
    evaluations: u32,
    seconds: F64,
    converged: bool,
    cancelled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    rms_error: Option<F64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<&'a str>,
}

#[derive(Serialize)]
struct HistoryView<'a> {
    error: Column<'a, IterationRecord>,
    seconds: Column<'a, IterationRecord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    iteration: Option<Iterations<'a>>,
}

#[derive(Serialize)]
struct JunctionsView<'a> {
    gap: Column<'a, JunctionReport>,
    tangent_angle_deg: Column<'a, JunctionReport>,
    curvature_jump: Column<'a, JunctionReport>,
    curvature_slope_jump: Column<'a, JunctionReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    curvature: Option<Column<'a, JunctionReport>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    curvature_slope: Option<Column<'a, JunctionReport>>,
}

#[derive(Serialize)]
struct FairnessView<'a> {
    /// Left out where it is 1, as it reads.
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<u32>,
    curvature_extrema: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    inflections: Option<u32>,
    roughness: F64,
    max_curvature_slope: F64,
    max_curvature: F64,
    leading_edge_radius: Option<F64>,
    junctions: JunctionsView<'a>,
}

#[derive(Serialize)]
struct ShapeView {
    max_thickness: F64,
    max_thickness_x: F64,
    max_camber: F64,
    max_camber_x: F64,
}

#[derive(Serialize)]
struct RunBackView {
    point: u32,
    distance: F64,
}

#[derive(Serialize)]
struct ReportView<'a> {
    max_deviation: F64,
    #[serde(skip_serializing_if = "Option::is_none")]
    worst_point: Option<u32>,
    rms_deviation: F64,
    section_max_deviation: Floats<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    run_back: Option<Option<RunBackView>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fairness: Option<FairnessView<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shape: Option<Option<ShapeView>>,
}

#[derive(Serialize)]
struct TransformView {
    #[serde(skip_serializing_if = "Option::is_none")]
    to: Option<&'static str>,
    nose: [F64; 2],
    trailing_edge: [F64; 2],
}

/// A run's transform as written, checked as the reader checks it.
fn transform_view(run: &Run) -> Checked<Option<TransformView>> {
    let Some(Transform { to, chord }) = &run.transform else { return Ok(None) };
    check_transform(chord).map_err(Wrong::of("transform"))?;
    let xy = |p: Vec2| [F64(p.x), F64(p.y)];
    // Its curve's chord is the one a file means without a word of it.
    let to = (*to != AlignTo::Curve).then(|| align_name(*to));
    Ok(Some(TransformView { to, nose: xy(chord.leading), trailing_edge: xy(chord.trailing) }))
}

#[derive(Serialize)]
struct MixSourceView<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    run: Option<u32>,
    name: &'a str,
    weight: F64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    locked: bool,
}

/// What a mix run was made of as written, checked as the reader checks it:
/// a run of a number `held` does not hold (sorted) is left out, as the
/// reader would forget it ([`forget_gone_sources`]).
fn mix_view<'a>(run: &'a Run, held: &[u32]) -> Checked<Option<Vec<MixSourceView<'a>>>> {
    let Some(sources) = &run.mix else { return Ok(None) };
    check_mix(sources, run.number).map_err(Wrong::of("mix"))?;
    let view = |s: &'a MixSource| MixSourceView {
        run: s.run.filter(|n| held.binary_search(n).is_ok()),
        name: &s.name,
        weight: F64(s.weight),
        locked: s.locked,
    };
    Ok(Some(sources.iter().map(view).collect()))
}

#[derive(Serialize)]
struct RunView<'a> {
    number: u32,
    date: &'a str,
    settings: SettingsView,
    #[serde(skip_serializing_if = "Option::is_none")]
    cut: Option<CutView<'a>>,
    curve: CurveView<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    transform: Option<TransformView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mix: Option<Vec<MixSourceView<'a>>>,
    outcome: OutcomeView<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    history: Option<HistoryView<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    report: Option<ReportView<'a>>,
}

#[derive(Serialize)]
struct FitView<'a> {
    number: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    settings: Option<SettingsView>,
    curve: CurveView<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    transform: Option<TransformView>,
    outcome: OutcomeView<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    history: Option<HistoryView<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    report: Option<ReportView<'a>>,
}

#[derive(Serialize)]
struct SearchOutcomeView<'a> {
    met: bool,
    cancelled: bool,
    control_points: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    deviation: Option<F64>,
    max_deviation: F64,
    fits: u32,
    evaluations: u32,
    seconds: F64,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<&'a str>,
}

/// A search without its fits, which the writer puts on lines of their own.
#[derive(Serialize)]
struct SearchView<'a> {
    number: u32,
    date: &'a str,
    settings: SettingsView,
    #[serde(skip_serializing_if = "Option::is_none")]
    cut: Option<CutView<'a>>,
    outcome: SearchOutcomeView<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ended_on: Option<u32>,
}

/// A count as the file holds it, a whole number up to 4294967295.
fn whole(key: &str, value: usize) -> Said<u32> {
    u32::try_from(value)
        .map_err(|_| crate::i18n::tf("core-check-too-large", &[("key", key.into()), ("value", crate::formatting::whole(value as u64))]))
}

fn settings_view(config: &SplineConfig, options: &OptimizationConfig) -> Said<SettingsView> {
    Ok(SettingsView {
        optimizer: options.optimizer.value(),
        degree: whole("degree", config.degree)?,
        control_points: whole("control_points", config.num_control_points)?,
        sections: whole("sections", config.num_sections)?,
        continuity: Spec(config.continuity),
        per_junction: config.junction_continuity.iter().copied().map(Spec).collect(),
        corners: config.split_at_corners,
        bezier: config.bezier,
        smoothing: F64(options.smoothing_weight),
        optimize_junctions: options.optimize_le_position,
        parameterization: options.parameterization.value(),
        tolerance: options.tolerance.map(F64),
        tolerance_metric: options.tolerance_metric.value(),
        knots: crate::models::placement_value(options.knot_placement),
        min_knot_gap: F64(options.min_knot_gap),
    })
}

/// Whether a cut is one of now: the junctions of the layout of `sections`
/// sections, in order, and no others. Its layout then goes without saying.
fn of_now(cut: &Cut, sections: usize) -> bool {
    cut.seams.len() + 1 == sections && cut.seams.iter().enumerate().all(|(k, s)| s.layout == Some(k))
}

fn cut_view(cut: &Cut, sections: usize) -> CutView<'_> {
    CutView { junctions: Junctions(&cut.junctions), corners: Corners(cut), layout: (!of_now(cut, sections)).then_some(Layout(&cut.seams)) }
}

/// Whether two floats are the same as the file holds them: bit for bit,
/// and any NaN the same as any other, as the file keeps no NaN's sign or
/// payload ([`F64`]). A value that goes without saying where it equals
/// another is then left out alike before and after it is read again.
fn same_float(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

/// Whether two lists of floats are the same as the file holds them.
fn same_bits(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(&x, &y)| same_float(x, y))
}

/// Whether every section has open uniform knots, bit for bit: then they go
/// without saying.
fn open_uniform(result: &FitResult) -> bool {
    result.section_knots.len() == result.section_control_points.len()
        && result
            .section_control_points
            .iter()
            .zip(&result.section_knots)
            .all(|(points, knots)| bspline_varpro::open_uniform_knots(result.degree, points.len()).is_ok_and(|u| same_bits(&u, knots)))
}

fn curve_view(result: &FitResult) -> Said<CurveView<'_>> {
    Ok(CurveView {
        degree: whole("degree", result.degree)?,
        points: SectionPoints(&result.section_control_points),
        knots: (!open_uniform(result)).then_some(SectionKnots(&result.section_knots)),
    })
}

fn outcome_view(result: &FitResult) -> Said<OutcomeView<'_>> {
    Ok(OutcomeView {
        error: F64(result.final_error),
        iterations: whole("iterations", result.num_iterations)?,
        evaluations: whole("evaluations", result.num_evaluations)?,
        seconds: F64(result.elapsed_seconds),
        converged: result.converged,
        cancelled: result.cancelled,
        rms_error: (!same_float(result.rms_error, result.final_error)).then_some(F64(result.rms_error)),
        message: Some(result.message.as_str()).filter(|m| !m.is_empty()),
    })
}

fn history_view(history: &[IterationRecord]) -> Said<Option<HistoryView<'_>>> {
    if history.is_empty() {
        return Ok(None);
    }
    for record in history {
        whole("iteration", record.iteration)?;
    }
    let counted = history.iter().enumerate().all(|(i, r)| r.iteration == i + 1);
    Ok(Some(HistoryView {
        error: Column(history, |r| r.error),
        seconds: Column(history, |r| r.elapsed_seconds),
        iteration: (!counted).then_some(Iterations(history)),
    }))
}

fn report_view(report: &Report) -> Said<ReportView<'_>> {
    let fairness = match &report.fairness {
        None => None,
        Some(f) => {
            // The sizes where every junction has one (a list of some is
            // written without them, and measured again where it is read).
            // Sizes are written when every junction has them; a curve of
            // one section has none to write.
            let sized = !f.junctions.is_empty() && f.junctions.iter().all(|j| j.size.is_some());
            let column = |of: fn(&JunctionReport) -> f64| sized.then(|| Column(&f.junctions, of));
            Some(FairnessView {
                version: (f.version != 1).then_some(f.version),
                curvature_extrema: whole("curvature_extrema", f.curvature_extrema)?,
                inflections: f.inflections.map(|n| whole("inflections", n)).transpose()?,
                roughness: F64(f.roughness),
                max_curvature_slope: F64(f.max_curvature_slope),
                max_curvature: F64(f.max_curvature),
                leading_edge_radius: f.leading_edge_radius.map(F64),
                junctions: JunctionsView {
                    gap: Column(&f.junctions, |j| j.gap),
                    tangent_angle_deg: Column(&f.junctions, |j| j.tangent_angle_deg),
                    curvature_jump: Column(&f.junctions, |j| j.curvature_jump),
                    curvature_slope_jump: Column(&f.junctions, |j| j.curvature_slope_jump),
                    curvature: column(|j| j.size.map_or(f64::NAN, |s| s.curvature)),
                    curvature_slope: column(|j| j.size.map_or(f64::NAN, |s| s.curvature_slope)),
                },
            })
        }
    };
    let shape = |s: &ShapeReport| ShapeView {
        max_thickness: F64(s.max_thickness),
        max_thickness_x: F64(s.max_thickness_x),
        max_camber: F64(s.max_camber),
        max_camber_x: F64(s.max_camber_x),
    };
    Ok(ReportView {
        max_deviation: F64(report.max_deviation),
        worst_point: report.worst_point.map(|i| whole("worst_point", i)).transpose()?,
        rms_deviation: F64(report.rms_deviation),
        section_max_deviation: Floats(&report.section_max_deviation),
        run_back: match report.run_back {
            None => None,
            Some(None) => Some(None),
            Some(Some((i, distance))) => Some(Some(RunBackView { point: whole("run_back.point", i)?, distance: F64(distance) })),
        },
        fairness,
        // A shape kept is a shape measured, whatever the flag says.
        shape: (report.shape_measured || report.shape.is_some()).then(|| report.shape.as_ref().map(shape)),
    })
}

/// A run's or fit's curve, outcome, history and report.
type Parts<'a> = (CurveView<'a>, OutcomeView<'a>, Option<HistoryView<'a>>, Option<ReportView<'a>>);

/// The settings of a run of its own, and its parts, on an outline of these
/// points, checked as the reader checks them and viewed.
fn run_parts<'a>(run: &'a Run, points: &[Vec2]) -> Checked<(SettingsView, Parts<'a>)> {
    let (config, options) = (&run.spline_config, &run.optimization_config);
    check_settings(config, options, points.len()).map_err(Wrong::of("settings"))?;
    let settings = settings_view(config, options).map_err(Wrong::of("settings"))?;
    if let Some(cut) = &run.cut {
        check_cut(cut, points, config).map_err(Wrong::of("cut"))?;
    }
    Ok((settings, fit_parts(run, Some(config.degree), sections_of(run.cut.as_ref()), points.len())?))
}

/// The settings of a fit of `search`, where they are not those the search
/// gives it, and its parts, as [`run_parts`].
fn search_fit_parts<'a>(search: &Search, fit: &'a Run, points: &[Vec2]) -> Checked<(Option<SettingsView>, Parts<'a>)> {
    let (config, options) = (&fit.spline_config, &fit.optimization_config);
    let derived = search.derived_fit_settings(&fit.result);
    let own = !same_settings((config, options), (&derived.0, &derived.1));
    let settings = match own {
        false => None,
        true => {
            check_settings(config, options, points.len()).map_err(Wrong::of("settings"))?;
            if let Some(cut) = &search.cut {
                check_fit_cut(cut, points, config, search.spline_config.num_sections).map_err(Wrong::of("cut"))?;
            }
            Some(settings_view(config, options).map_err(Wrong::of("settings"))?)
        }
    };
    Ok((settings, fit_parts(fit, own.then_some(config.degree), sections_of(search.cut.as_ref()), points.len())?))
}

/// A search without its fits, on an outline of these points, checked as
/// the reader checks it and viewed.
fn search_view<'a>(search: &'a Search, points: &[Vec2]) -> Checked<SearchView<'a>> {
    let (config, options) = (&search.spline_config, &search.optimization_config);
    check_search_settings(config, options, points.len()).map_err(Wrong::of("settings"))?;
    let settings = settings_view(config, options).map_err(Wrong::of("settings"))?;
    if let Some(cut) = &search.cut {
        check_cut(cut, points, config).map_err(Wrong::of("cut"))?;
    }
    let o = &search.outcome;
    let count = |key: &str, value: usize| whole(key, value).map_err(Wrong::of(""));
    Ok(SearchView {
        number: search.number,
        date: &search.timestamp,
        settings,
        cut: search.cut.as_ref().map(|cut| cut_view(cut, config.num_sections)),
        outcome: SearchOutcomeView {
            met: o.met,
            cancelled: o.cancelled,
            control_points: count("control_points", o.control_points)?,
            deviation: o.deviation.map(F64),
            max_deviation: F64(o.max_deviation),
            fits: count("fits", o.fits)?,
            evaluations: count("evaluations", o.evaluations)?,
            seconds: F64(o.seconds),
            message: Some(o.message.as_str()).filter(|m| !m.is_empty()),
        },
        ended_on: search.ended_on,
    })
}

/// Whether the writer would write `run`, of its own or a fit of `search`,
/// on an outline of these points, but for its numbers, transform and mix;
/// the error is at `place`.
pub(super) fn check_run(run: &Run, search: Option<&Search>, points: &[Vec2], place: &str) -> Result<()> {
    match search {
        None => run_parts(run, points).map(drop),
        Some(search) => search_fit_parts(search, run, points).map(drop),
    }
    .map_err(|w| w.at(place))
}

/// [`check_run`] of a search without its fits.
pub(super) fn check_search(search: &Search, points: &[Vec2], place: &str) -> Result<()> {
    search_view(search, points).map(drop).map_err(|w| w.at(place))
}

/// A run's or fit's [`Parts`], checked and viewed; of an outline of
/// `points` points.
fn fit_parts(run: &Run, settings_degree: Option<usize>, sections: Option<usize>, points: usize) -> Checked<Parts<'_>> {
    check_curve(&run.result, settings_degree, sections).map_err(Wrong::of("curve"))?;
    let curve = curve_view(&run.result).map_err(Wrong::of("curve"))?;
    let outcome = outcome_view(&run.result).map_err(Wrong::of("outcome"))?;
    let history = history_view(&run.loss_history).map_err(Wrong::of("history"))?;
    let report = match &run.result.report {
        None => None,
        Some(report) => {
            check_report(report, run.result.section_control_points.len(), points).map_err(Wrong::of("report"))?;
            Some(report_view(report).map_err(Wrong::of("report"))?)
        }
    };
    Ok((curve, outcome, history, report))
}

/// Whether two settings are the same as the file holds them, their floats
/// bit for bit ([`same_float`]).
fn same_settings(a: (&SplineConfig, &OptimizationConfig), b: (&SplineConfig, &OptimizationConfig)) -> bool {
    let (o, p) = (a.1, b.1);
    a.0 == b.0
        && o.optimizer == p.optimizer
        && o.optimize_le_position == p.optimize_le_position
        && same_float(o.smoothing_weight, p.smoothing_weight)
        && o.parameterization == p.parameterization
        && match (o.tolerance, p.tolerance) {
            (Some(x), Some(y)) => same_float(x, y),
            (x, y) => x.is_none() && y.is_none(),
        }
        && o.tolerance_metric == p.tolerance_metric
        && o.knot_placement == p.knot_placement
        && same_float(o.min_knot_gap, p.min_knot_gap)
}

/// The unit a writer writes next.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Next {
    Head,
    Airfoil(usize),
    Run(usize, usize),
    Search(usize, usize),
    End,
    Done,
}

/// The members of the head, as the writer took them.
struct HeadOf {
    created: String,
    saved: String,
    app: String,
    platform: String,
    next_run: u32,
    next_search: u32,
}

/// Writes a project file of format 4 in steps to a [`Sink`], so that a
/// window can show how far the saving is and can give it up. It writes the
/// project as it was when the writer was made: its lists are copied as
/// pointers, so the window may change the project meanwhile. A step
/// ([`Self::advance`]) checks one unit with the reader's checks and writes
/// it: the head, an airfoil's head, a run, or a search with its fits. A
/// unit that the reader would refuse stops the writing with "<place>:
/// <problem>.", and [`Self::finish`] then gives the error instead of the
/// sink.
pub struct ProjectWriter<S: Sink> {
    head: HeadOf,
    airfoils: Vec<Arc<ProjectAirfoil>>,
    /// The runs of its own of each airfoil.
    runs: Vec<Vec<Arc<Run>>>,
    /// The searches of each airfoil, each with its fits.
    searches: Vec<Vec<(Arc<Search>, Vec<Arc<Run>>)>>,
    /// The numbers of every run and fit, sorted: the runs a mix's source
    /// can name.
    held: Vec<u32>,
    next: Next,
    numbers: Numbers,
    /// The weight of the units written, and of all: the floats each holds,
    /// and 8.
    written: u64,
    total: u64,
    buffer: Vec<u8>,
    sink: S,
    failed: Option<Error>,
}

/// The weight of a run or fit, for the progress: the floats it holds (its
/// settings' three and its outcome's three among them), and 8.
fn weight_of(run: &Run) -> u64 {
    let r = &run.result;
    let points: usize = r.section_control_points.iter().map(Vec::len).sum();
    let knots: usize = r.section_knots.iter().map(Vec::len).sum();
    let report = r.report.as_ref().map_or(0, |report| {
        let fairness = report.fairness.as_ref().map_or(0, |f| 5 + 6 * f.junctions.len());
        2 + report.section_max_deviation.len() + fairness + 4 * usize::from(report.shape.is_some())
    });
    (2 * points + knots + 2 * run.loss_history.len() + report + 6 + 8) as u64
}

/// The weight of a search with its fits: its settings' and outcome's
/// floats, and 8, and its fits'.
fn search_weight(fits: &[Arc<Run>]) -> u64 {
    6 + 8 + fits.iter().map(|r| weight_of(r)).sum::<u64>()
}

impl<S: Sink> ProjectWriter<S> {
    /// Saves `project` now: stamps it as saved now, by this application on
    /// this platform, and writes it to `sink`.
    pub fn new(project: &mut ProjectFile, sink: S) -> Self {
        project.saved = now_iso();
        project.app = crate::VERSION.into();
        project.platform = platform();
        Self::unstamped(project, sink)
    }

    /// Writes `project` to `sink` as it is, not stamped.
    pub fn unstamped(project: &ProjectFile, sink: S) -> Self {
        let n = project.airfoils.len();
        let index: HashMap<AirfoilKey, usize> = project.airfoils.iter().enumerate().map(|(i, a)| (a.key, i)).collect();
        let mut runs: Vec<Vec<Arc<Run>>> = vec![vec![]; n];
        let mut searches: Vec<Vec<(Arc<Search>, Vec<Arc<Run>>)>> = (0..n).map(|_| vec![]).collect();
        let mut failed = None;
        let mut slot: HashMap<u32, (usize, usize)> = HashMap::new();
        for s in &project.searches {
            match index.get(&s.airfoil) {
                Some(&a) => {
                    // Fits go with the first search of their number; another
                    // of that number is refused when it is written.
                    slot.entry(s.number).or_insert((a, searches[a].len()));
                    searches[a].push((s.clone(), vec![]));
                }
                None => {
                    failed.get_or_insert_with(|| Error::new(crate::i18n::tf("core-save-search-airfoil-missing", &[("search", s.number.into())])));
                }
            }
        }
        for r in &project.runs {
            match r.search {
                None => match index.get(&r.airfoil) {
                    Some(&a) => runs[a].push(r.clone()),
                    None => {
                        failed.get_or_insert_with(|| Error::new(crate::i18n::tf("core-project-run-airfoil-missing", &[("run", r.number.into())])));
                    }
                },
                Some(s) => match slot.get(&s) {
                    Some(&(a, k)) => searches[a][k].1.push(r.clone()),
                    None => {
                        failed.get_or_insert_with(|| Error::new(crate::i18n::tf("core-save-run-search-missing", &[("run", r.number.into()), ("search", s.into())])));
                    }
                },
            }
        }
        let mut held: Vec<u32> = project.runs.iter().map(|r| r.number).collect();
        held.sort_unstable();
        let total = 8
            + project.airfoils.iter().map(|a| 2 * a.outline.coordinates.len() as u64 + 8).sum::<u64>()
            + runs.iter().flatten().map(|r| weight_of(r)).sum::<u64>()
            + searches.iter().flatten().map(|(_, fits)| search_weight(fits)).sum::<u64>();
        ProjectWriter {
            head: HeadOf {
                created: project.created.clone(),
                saved: project.saved.clone(),
                app: project.app.clone(),
                platform: project.platform.clone(),
                next_run: project.next_run,
                next_search: project.next_search,
            },
            airfoils: project.airfoils.clone(),
            runs,
            searches,
            held,
            next: if failed.is_some() { Next::Done } else { Next::Head },
            numbers: Numbers::default(),
            written: 0,
            total,
            buffer: Vec::new(),
            sink,
            failed,
        }
    }

    /// The share of the project that is written, 0 to 1.
    pub fn progress(&self) -> f32 {
        match self.next {
            Next::Done => 1.0,
            _ => (self.written as f64 / self.total as f64) as f32,
        }
    }

    /// Writes on by one unit; false when everything is written, or a unit
    /// could not be.
    pub fn advance(&mut self) -> bool {
        if self.next == Next::Done {
            return false;
        }
        if let Err(e) = self.step() {
            self.failed = Some(e);
            self.next = Next::Done;
        }
        if self.buffer.len() >= CHUNK {
            if let Err(e) = self.sink.write(&self.buffer) {
                self.failed.get_or_insert(e);
                self.next = Next::Done;
            }
            self.buffer.clear();
        }
        self.next != Next::Done
    }

    /// Writes what is left and gives the sink, which holds the whole file;
    /// or the error that stopped the writing, the sink then dropped.
    pub fn finish(mut self) -> Result<S> {
        while self.advance() {}
        if let Some(e) = self.failed {
            return Err(e);
        }
        self.sink.write(&self.buffer)?;
        Ok(self.sink)
    }

    /// The sink the bytes go to, as it is now: one that learns later that
    /// its save was given up (the browser's picker cancelled) says so.
    pub fn sink(&self) -> &S {
        &self.sink
    }

    /// The place of airfoil `a` (from 0).
    fn airfoil_place(&self, a: usize) -> String {
        places::airfoil_named(a + 1, self.airfoils[a].outline.display_name())
    }

    fn json(&mut self, value: &impl Serialize) -> Result<()> {
        serde_json::to_writer(&mut self.buffer, value).map_err(|e| Error::new(format!("{}.", super::said::serde_text(&e.to_string()))))
    }

    fn step(&mut self) -> Result<()> {
        match self.next {
            Next::Head => {
                let head = &self.head;
                for (key, value) in [("next_run", head.next_run), ("next_search", head.next_search)] {
                    check_counter(key, value).map_err(|p| Error::new(places::text(&crate::i18n::t("core-place-head"), &p)))?;
                }
                let texts = [("created", head.created.clone()), ("saved", head.saved.clone()), ("app", head.app.clone()), ("platform", head.platform.clone())];
                let counters = [("next_run", head.next_run), ("next_search", head.next_search)];
                self.buffer.extend_from_slice(format!("{{\"format_version\":{FORMAT_VERSION},\n").as_bytes());
                for (key, value) in texts {
                    self.buffer.extend_from_slice(format!("\"{key}\":").as_bytes());
                    self.json(&value)?;
                    self.buffer.extend_from_slice(b",\n");
                }
                for (key, value) in counters {
                    self.buffer.extend_from_slice(format!("\"{key}\":{value},\n").as_bytes());
                }
                self.buffer.extend_from_slice(b"\"airfoils\":[");
                self.written += 8;
                self.next = if self.airfoils.is_empty() { Next::End } else { Next::Airfoil(0) };
            }
            Next::Airfoil(a) => {
                let airfoil = self.airfoils[a].clone();
                let outline = &airfoil.outline;
                check_points(outline.coordinates.len()).map_err(|p| Error::new(places::text(&self.airfoil_place(a), &p)))?;
                self.buffer.extend_from_slice(if a == 0 { b"\n" } else { b",\n" });
                self.json(&AirfoilHeadView {
                    name: &outline.name,
                    file: &outline.filename,
                    decimals: outline.precision,
                    align: airfoil.align.map(align_name),
                    points: FlatView(&outline.coordinates),
                })?;
                self.buffer.pop();
                self.buffer.extend_from_slice(b",\"runs\":[");
                self.written += 2 * outline.coordinates.len() as u64 + 8;
                self.next = match self.runs[a].is_empty() {
                    false => Next::Run(a, 0),
                    true => self.after_runs(a, false),
                };
            }
            Next::Run(a, k) => {
                let run = self.runs[a][k].clone();
                let place = places::within(&self.airfoil_place(a), &places::run(run.number));
                let airfoil = self.airfoils[a].clone();
                let view = self.run_view(&run, &airfoil.outline.coordinates).map_err(|w| w.at(&place))?;
                self.buffer.extend_from_slice(if k == 0 { b"\n" } else { b",\n" });
                self.json(&view)?;
                self.written += weight_of(&run);
                self.next = match k + 1 < self.runs[a].len() {
                    true => Next::Run(a, k + 1),
                    false => self.after_runs(a, true),
                };
            }
            Next::Search(a, k) => {
                let (search, fits) = self.searches[a][k].clone();
                let place = places::within(&self.airfoil_place(a), &places::search(search.number));
                let airfoil = self.airfoils[a].clone();
                self.write_search(&search, &fits, &airfoil.outline.coordinates, &place, k == 0)?;
                self.written += search_weight(&fits);
                self.next = match k + 1 < self.searches[a].len() {
                    true => Next::Search(a, k + 1),
                    false => {
                        self.buffer.extend_from_slice(b"\n]}");
                        self.after_airfoil(a)
                    }
                };
            }
            Next::End => {
                self.buffer.extend_from_slice(if self.airfoils.is_empty() { b"]}\n" } else { b"\n]}\n" });
                self.next = Next::Done;
            }
            Next::Done => {}
        }
        Ok(())
    }

    /// Closes an airfoil's runs (`had` some) and opens its searches; the
    /// unit after.
    fn after_runs(&mut self, a: usize, had: bool) -> Next {
        self.buffer.extend_from_slice(if had { b"\n],\"searches\":[" } else { b"],\"searches\":[" });
        if self.searches[a].is_empty() {
            self.buffer.extend_from_slice(b"]}");
            return self.after_airfoil(a);
        }
        Next::Search(a, 0)
    }

    fn after_airfoil(&self, a: usize) -> Next {
        if a + 1 < self.airfoils.len() {
            Next::Airfoil(a + 1)
        } else {
            Next::End
        }
    }

    /// A run of its own, checked as the reader checks it.
    fn run_view<'a>(&mut self, run: &'a Run, points: &[Vec2]) -> Checked<RunView<'a>> {
        self.numbers.run(run.number)?;
        check_below(run.number, self.head.next_run, "next_run")?;
        let (settings, (curve, outcome, history, report)) = run_parts(run, points)?;
        let transform = transform_view(run)?;
        let mix = mix_view(run, &self.held)?;
        Ok(RunView {
            number: run.number,
            date: &run.timestamp,
            settings,
            cut: run.cut.as_ref().map(|cut| cut_view(cut, run.spline_config.num_sections)),
            curve,
            transform,
            mix,
            outcome,
            history,
            report,
        })
    }

    /// A search with its fits, checked as the reader checks it.
    fn write_search(&mut self, search: &Search, fits: &[Arc<Run>], points: &[Vec2], place: &str, first: bool) -> Result<()> {
        self.numbers.search(search.number).map_err(|w| w.at(place))?;
        check_below(search.number, self.head.next_search, "next_search").map_err(|w| w.at(place))?;
        let head = search_view(search, points).map_err(|w| w.at(place))?;
        if fits.is_empty() {
            return Err(Wrong::new("", crate::i18n::t("core-check-no-fits")).at(place));
        }
        let mut views = Vec::with_capacity(fits.len());
        for fit in fits {
            let fit_place = places::within(place, &places::fit(fit.number));
            views.push(self.fit_view(search, fit, points).map_err(|w| w.at(&fit_place))?);
        }
        check_ended_on(search, fits.iter().map(|f| &**f)).map_err(|w| w.at(place))?;
        self.buffer.extend_from_slice(if first { b"\n" } else { b",\n" });
        self.json(&head)?;
        self.buffer.pop();
        self.buffer.extend_from_slice(b",\"fits\":[");
        for (k, view) in views.iter().enumerate() {
            self.buffer.extend_from_slice(if k == 0 { b"\n" } else { b",\n" });
            self.json(view)?;
        }
        self.buffer.extend_from_slice(b"\n]}");
        Ok(())
    }

    /// A fit of `search` on an outline of `points` points, checked as the
    /// reader checks it: written with its settings only where they are not
    /// those the search gives it.
    fn fit_view<'a>(&mut self, search: &Search, fit: &'a Run, points: &[Vec2]) -> Checked<FitView<'a>> {
        // The file keeps a fit's airfoil, date and cut as its search's.
        if fit.airfoil != search.airfoil {
            return Err(Wrong::new("", crate::i18n::t("core-check-fit-airfoil")));
        }
        if fit.timestamp != search.timestamp {
            return Err(Wrong::new("", crate::i18n::t("core-check-fit-date")));
        }
        if fit.cut != search.cut {
            return Err(Wrong::new("", crate::i18n::t("core-check-fit-cut")));
        }
        self.numbers.run(fit.number)?;
        check_below(fit.number, self.head.next_run, "next_run")?;
        let (settings, (curve, outcome, history, report)) = search_fit_parts(search, fit, points)?;
        let transform = transform_view(fit)?;
        // A mix is a run of its own; a fit of a search has none to write.
        if fit.mix.is_some() {
            return Err(Wrong::new("mix", crate::i18n::t("core-check-mix-of-fit")));
        }
        Ok(FitView { number: fit.number, settings, curve, transform, outcome, history, report })
    }
}

/// The bytes of a project file of `project` as it is, not stamped as saved
/// now.
pub fn project_bytes(project: &ProjectFile) -> Result<Vec<u8>> {
    ProjectWriter::unstamped(project, Vec::new()).finish()
}

#[cfg(test)]
mod tests;
