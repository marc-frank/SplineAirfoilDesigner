//! The trace (design language, The trace): a recorder strip under the profile,
//! as wide as it, that unrolls the outline from the upper trailing edge round
//! the nose to the lower trailing edge on the comb's own station measure. The
//! deviation channel plots how far each data point lies from the curve, the
//! curvature channel how the curve bends; the station axis under them names the
//! sides, which zoom the trace to them.
//!
//! It reads what the profile already holds: the data, the curves on
//! screen (a finished fit's, or a running fit's last step) and their foot
//! points, so it is the same on the desktop and in the browser.

use std::time::Duration;

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2 as EVec2};

use spline_airfoil_designer::analysis::{deviation_text, jump_text, keeps_within, resolved_deviation, tolerance_text};
use spline_airfoil_designer::formatting::{fixed, number};
use spline_airfoil_designer::bspline_varpro::airfoil::{interp, leading_edge};
use spline_airfoil_designer::bspline_varpro::diagnostics::CurvatureProfile;
use spline_airfoil_designer::geometry::{ChordFrame, Place};
use spline_airfoil_designer::{BSpline, Vec2};

use crate::overlays::{
    chain_orientation, comb_reference, comb_values, data_curvature, orientation, polyline_stations, shown_sign,
    Quantity, Stations,
};
use crate::menu::{self, Menu};
use crate::plots::{pointed_at, MainPlot};
use crate::theme::{nearest_on_segment, size, typeface, Line, Palette};

/// The deviation channel's one line before the first fit.
fn not_fitted() -> &'static str {
    crate::i18n::s("plots-trace-not-fitted")
}

/// The deviation channel's one line of a stored mix.
fn mix_line() -> &'static str {
    crate::i18n::s("plots-trace-mix")
}

/// Each channel's one line after a failed fit.
fn failed_line() -> &'static str {
    crate::i18n::s("plots-trace-failed")
}

/// The option of the Curvature points popover.
pub fn data_curvature_label() -> &'static str {
    crate::i18n::s("plots-trace-data-curvature")
}

/// The context menu's entry.
fn show_on_profile_label() -> &'static str {
    crate::i18n::s("plots-trace-show-on-profile")
}

/// The way back from a zoomed trace, at the axis row's right end.
fn whole_outline() -> &'static str {
    crate::i18n::s("plots-trace-whole-outline")
}

/// The side names, which are the zoom presets 1 to 3 (0 is the whole
/// outline).
pub fn side_names() -> [&'static str; 3] {
    use crate::i18n::s;
    [s("plots-trace-upper-side"), s("plots-trace-nose"), s("plots-trace-lower-side")]
}
/// The nose: where x/c is below this on both sides.
const NOSE_XC: f64 = 0.05;
/// Where on its side "Upper side" and "Lower side" stand: mid-chord.
const SIDE_NAME_XC: f64 = 0.5;
/// The x/c of the station axis's ticks on each side, with the rank their
/// labels are placed by under the 14-point rule: the nose, 1 and 0.4 first,
/// the finest last. The design's list (to 0.02) with the mockup's 0.01 and
/// 0.002, so the stretched nose keeps labels too.
const TICKS: [(f64, usize); 9] = [(0.4, 2), (0.2, 3), (0.6, 4), (0.8, 5), (0.1, 6), (0.05, 7), (0.02, 8), (0.01, 9), (0.002, 10)];
/// The least stretch of the outline the trace zooms to.
const LEAST_SPAN: f64 = 1e-4;
/// The outline's shape, and with it the curvature line, is measured anew
/// at most this often while a fit runs (ten times a second).
const LIVE_SHAPE: Duration = Duration::from_millis(100);
/// An axis with fewer of its listed ticks in view than this has round
/// values of what is in view as well ([`round_values`]).
const LEAST_TICKS: usize = 3;
/// Where the outline is read for the round x/c in view: at so many
/// stations of the stretch.
const ROUND_SAMPLES: usize = 201;
/// The scale of the curvature channel: ticks at these values of the
/// quantity, and their negatives.
const CURVATURE_TICKS: [f64; 4] = [1.0, 10.0, 100.0, 1000.0];

/// A channel of the trace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Deviation,
    Curvature,
}

impl Channel {
    /// Both, top to bottom.
    pub const ALL: [Channel; 2] = [Channel::Deviation, Channel::Curvature];
}

/// The channels a sheet `sheet` tall shows of those `wanted` (top to
/// bottom), each with its height: all of them at 64, 52 or 48 as the sheet
/// allows, else the one last chosen at 48 while the sheet is at least 280,
/// else none (design language, The trace: Heights).
pub fn channels(sheet: f32, wanted: &[Channel], last: Channel) -> Vec<(Channel, f32)> {
    if wanted.is_empty() {
        return vec![];
    }
    if let Some(&(_, h)) = size::TRACE_CHANNELS.iter().find(|(at, _)| sheet >= *at) {
        return wanted.iter().map(|c| (*c, h)).collect();
    }
    if sheet >= size::TRACE_ONE_CHANNEL {
        let one = if wanted.contains(&last) { last } else { wanted[0] };
        return vec![(one, size::TRACE_CHANNELS[size::TRACE_CHANNELS.len() - 1].1)];
    }
    vec![]
}

/// The least and the most height of each of `n` channels in a sheet
/// `sheet` tall, as the rule above the trace drags it: the last step's
/// (48), and what leaves the sheet its minimum (`SHEET_MIN_HEIGHT`, the
/// title row, the legend strip and a profile) beside the axis row.
pub fn channel_range(sheet: f32, n: usize) -> (f32, f32) {
    let least = size::TRACE_CHANNELS[size::TRACE_CHANNELS.len() - 1].1;
    let most = ((sheet - size::SHEET_MIN_HEIGHT - size::TRACE_AXIS) / n.max(1) as f32).floor();
    (least, most.max(least))
}

/// The channels `channels` chose (which of them show) at the height the
/// user dragged, `chosen`, within what a sheet `sheet` tall allows; at
/// the steps' height where none was dragged.
pub fn dragged(sheet: f32, channels: Vec<(Channel, f32)>, chosen: Option<f32>) -> Vec<(Channel, f32)> {
    let Some(h) = chosen else { return channels };
    let (least, most) = channel_range(sheet, channels.len());
    channels.into_iter().map(|(c, _)| (c, h.clamp(least, most))).collect()
}

/// The trace's height with these channels: theirs and the axis row's.
pub fn height(channels: &[(Channel, f32)]) -> f32 {
    if channels.is_empty() {
        0.0
    } else {
        channels.iter().map(|(_, h)| h).sum::<f32>() + size::TRACE_AXIS
    }
}

/// What the shown run is, for the trace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    /// An airfoil and no fit.
    #[default]
    NotFitted,
    /// A fit runs: its steps arrive as they come.
    Fitting,
    Fitted,
    /// The run was cancelled: its curve is the step it ended on.
    Cancelled,
    /// The last fit failed.
    Failed,
}

/// The limits the deviation is drawn against.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Corridor {
    /// A fixed count: no corridor.
    #[default]
    None,
    /// A largest-deviation tolerance: phantom lines at plus and minus it.
    Max(f64),
    /// An RMS target: a dotted pair at plus and minus it, and a solid line
    /// at the fit's RMS deviation where there is one.
    Rms { tolerance: f64, rms: Option<f64> },
}

impl Corridor {
    fn tolerance(self) -> Option<f64> {
        match self {
            Corridor::None => None,
            Corridor::Max(t) | Corridor::Rms { tolerance: t, .. } => Some(t),
        }
    }
}

/// What the app tells the trace of the shown run beside its curve.
#[derive(Debug, Clone, Default)]
pub struct TraceFacts {
    pub state: State,
    /// The curve is a stored mix's, whose data are points of it: no
    /// deviation, drawn or read out.
    pub of_mix: bool,
    /// The airfoil has runs, though none may be shown.
    pub has_runs: bool,
    /// The curve changes from frame to frame though no fit runs (the
    /// weights of a mix are dragged): its shape is measured as while one
    /// does.
    pub live: bool,
    pub corridor: Corridor,
    /// Whether a stem beyond the corridor is a miss: the profile's
    /// ([`crate::plots::ProfileFacts::missed`]).
    pub missed: bool,
    /// The data's rounding (the report's "Data rounding").
    pub rounding: Option<f64>,
    /// Each junction's chip, in chain order: the profile's.
    pub junctions: Vec<crate::plots::JunctionChip>,
    /// A popup or a dialog is open: Esc is its, not the pinned hairline's.
    pub popup_open: bool,
    /// Data rows selected in the Points table (control rows are distinct).
    pub selected_points: Vec<usize>,
}

/// A line of the trace, by station: the stations and the values.
type Marks = [Vec<f64>; 2];

/// What the trace shows, to go on from to what it shows next: the
/// deviations and their scale's end, and the curvature on its compressed
/// scale with that scale's ends and reference.
#[derive(Debug, Clone, Default)]
struct Shown {
    deviation: Marks,
    range: f64,
    curvature: Marks,
    scale: [f64; 3],
}

/// The trace on its way with the profile's curve
/// ([`MainPlot::on_its_way`]): since when, how far, and from what.
struct Way {
    start: f64,
    at: f64,
    from: Shown,
}

impl Way {
    /// `to` at `station`, or as far there from where `line` was.
    fn value(&self, line: &Marks, station: f64, to: f64) -> f64 {
        egui::lerp(interp(station, &line[0], &line[1])..=to, self.at)
    }
}

/// What the last frame drew (the tests read it).
#[derive(Debug, Clone, Default)]
pub struct Drawn {
    /// The values drawn, which the next curve's go on from.
    shown: Shown,
    pub id: Option<egui::Id>,
    pub rect: Option<Rect>,
    /// Each channel's title line and plot area, top to bottom.
    pub channels: Vec<(Channel, Rect, Rect)>,
    pub axis: Option<Rect>,
    /// The channels' titles.
    pub titles: Vec<String>,
    /// The deviation channel's single stems, those of them beyond the
    /// tolerance, and the pixel columns drawn as bands where stems crowd.
    pub stems: usize,
    pub beyond: usize,
    pub bands: usize,
    /// Where the stems and the bands end.
    pub tips: Vec<Pos2>,
    /// A running fit's largest deviation, as the title line says it.
    pub largest: Option<String>,
    /// The corridor's lines (screen y) and the legend's entries.
    pub corridor: Vec<f32>,
    pub legend: Vec<String>,
    /// The legend's entries the title line had no room for: the title's
    /// tooltip says them.
    pub legend_dropped: Vec<String>,
    pub rounding_band: bool,
    pub worst: Option<String>,
    pub worst_tag: Option<Rect>,
    /// The worst stem's x, which its tag stands over.
    pub worst_stem: Option<f32>,
    /// The curvature line's points, whether it is long-dashed, the data's
    /// own curvature dots, the curvature points (extrema, inflections).
    pub curvature_points: usize,
    /// The compared runs' lines drawn, both channels: each with its run's
    /// place among them and its channel's plot area; the shown run's
    /// curvature line, a stretch a section.
    pub compared: Vec<(usize, Rect, Vec<Pos2>)>,
    pub curve: Vec<Vec<Pos2>>,
    /// The compared run whose line is under the pointer, and the one
    /// clicked there.
    pub compared_hover: Option<usize>,
    pub compared_clicked: Option<usize>,
    pub dashed: bool,
    pub data_dots: usize,
    pub extrema: usize,
    pub inflections: usize,
    pub junctions: Vec<(Rect, String, bool)>,
    /// "Compressed scale" in the curvature channel's title line.
    pub compressed: Option<Rect>,
    /// The curvature scale's labels (y, text).
    pub scale: Vec<(f32, String)>,
    /// The station axis's labels (x, text), from the left, where each it
    /// had no room for would have stood (left, right), and the side names
    /// (where, text, drawn in ink).
    pub labels: Vec<(f32, String)>,
    pub labels_dropped: Vec<(f32, f32)>,
    pub names: Vec<(Rect, String, bool)>,
    /// Each side name's anchor (x), in the order of `names`: where its
    /// side passes x/c 0.5, the nose's at the leading edge.
    pub anchors: Vec<f32>,
    pub whole: Option<Rect>,
    /// The one-line messages in the channels.
    pub messages: Vec<String>,
    /// The hairline's x and its readout; a pinned probe's triangle on
    /// the station axis; the pencil hairline under the pointer while the
    /// probe is pinned elsewhere.
    pub hairline: Option<f32>,
    pub readout: Option<String>,
    pub readout_at: Option<Rect>,
    pub pin: Option<Rect>,
    /// Selected data stations visible in the trace.
    #[cfg(test)]
    pub selected_stations: Vec<(usize, f32)>,
    pub pointer_line: Option<f32>,
    /// The stretch of the outline in view, 0 to 1.
    pub view: (f64, f64),
    /// The profile's generation the stems are of, and the curvature
    /// channel's quantity.
    pub generation: u64,
    pub quantity: Quantity,
}

/// The station axis of an outline: its ticks, where the leading edge is
/// and the side names' stretches (none for an outline that is not a
/// two-sided airfoil).
#[derive(Debug, Clone, Default)]
struct Axis {
    /// Station, label and rank (the lower, the sooner its label is placed).
    ticks: Vec<(f64, String, usize)>,
    leading: Option<f64>,
    /// The upper side's, the nose's and the lower side's ([`side_names`]).
    stretches: Option<[(f64, f64); 3]>,
    /// The station each side name stands at, in the order of `stretches`:
    /// a side's where it passes x/c 0.5 (the crossing nearest the leading
    /// edge; the middle of its stretch where it never does), the nose's at
    /// the leading edge.
    anchors: Option<[f64; 3]>,
    /// The outline runs clockwise: the stations run from the trailing
    /// edge along the lower side, so the lower side comes first.
    clockwise: bool,
}

impl Axis {
    /// The side a station is on, as the readout says it: ", upper side",
    /// ", nose", or nothing on an outline without sides.
    #[cfg(test)]
    fn side_at(&self, station: f64) -> &'static str {
        match self.side_key(station) {
            "upper" => ", upper side",
            "lower" => ", lower side",
            "nose" => ", nose",
            _ => "",
        }
    }

    /// The side a station is on, as the readout's message chooses it
    /// (`plots-trace-place`): "upper", "lower", "nose", or "none" on an
    /// outline without sides.
    fn side_key(&self, station: f64) -> &'static str {
        let (Some(le), Some(_)) = (self.leading, self.stretches) else { return "none" };
        let (before, after) = if self.clockwise { ("lower", "upper") } else { ("upper", "lower") };
        match station.total_cmp(&le) {
            std::cmp::Ordering::Less => before,
            std::cmp::Ordering::Greater => after,
            std::cmp::Ordering::Equal => "nose",
        }
    }
}

/// The round values between `min` and `max`: 1, 2 or 5 times a power of ten
/// apart, two or more, as an axis `size` long would tick them.
fn round_values(min: f64, max: f64, size: f32) -> Vec<f64> {
    crate::axes::tick_values(min, max, f64::from(size), false).into_iter().next().map_or(vec![], |major| major.values)
}

/// The station between two samples (station, x/c) where the outline passes
/// x/c `v` (one that starts there passed it before).
fn crossing(a: (f64, f64), b: (f64, f64), v: f64) -> Option<f64> {
    let (from, to) = (a.1 - v, b.1 - v);
    (from != 0.0 && from * to <= 0.0).then(|| a.0 + from / (from - to) * (b.0 - a.0))
}

/// The station axis of an outline sampled in order: (station, point),
/// with its leading edge (station, point) as [`leading_on_curves`] or
/// [`leading_on_data`] finds it. The sides are named by the outline's
/// orientation ([`orientation`]): listed counterclockwise (Selig order)
/// the upper side comes first, listed clockwise the lower, so each side's
/// name stands over that side whichever end its points are listed from.
fn axis_of(samples: &[(f64, Vec2)], (le, leading): (f64, Vec2)) -> Axis {
    let n = samples.len();
    if n < 3 {
        return Axis::default();
    }
    axis_on(samples, le, leading, (samples[0].1 + samples[n - 1].1) / 2.0)
}

/// [`axis_of`] along a chord given, from `leading` (at station `le`) to
/// `trailing`: a fit's samples along the data's own chord, so the axis's
/// "0" is the data's leading edge, where the readout, the report and the
/// log measure places from and a cut puts its junction.
fn axis_on(samples: &[(f64, Vec2)], le: f64, leading: Vec2, trailing: Vec2) -> Axis {
    let n = samples.len();
    if n < 3 {
        return Axis::default();
    }
    let (first, last) = (samples[0].1, samples[n - 1].1);
    let chord = trailing - leading;
    let c2 = chord.norm_squared();
    if c2 <= 0.0 {
        return Axis::default();
    }
    let xc = |q: Vec2| (q - leading).dot(&chord) / c2;
    let x: Vec<f64> = samples.iter().map(|s| xc(s.1)).collect();
    let half = 0.5 * chord.norm();
    let two_sided = samples[0].0 < le && le < samples[n - 1].0 && (first - leading).norm() > half && (last - leading).norm() > half;
    let mut axis = Axis::default();
    // The ends, labelled with their x/c ("1" on an airfoil).
    for k in [0, n - 1] {
        axis.ticks.push((samples[k].0, number(x[k], ".2g"), 1));
    }
    // Wherever the outline passes each value, and x/c 0.5 (the sides'
    // names stand there; no tick).
    let crossing = |j: usize, v: f64| crossing((samples[j].0, x[j]), (samples[j + 1].0, x[j + 1]), v);
    let mut crossings: Vec<Vec<f64>> = vec![vec![]; TICKS.len()];
    let mut halves: Vec<f64> = vec![];
    for j in 0..n - 1 {
        for (k, (v, rank)) in TICKS.iter().enumerate() {
            if let Some(s) = crossing(j, *v) {
                crossings[k].push(s);
                axis.ticks.push((s, number(*v, "g"), *rank));
            }
        }
        halves.extend(crossing(j, SIDE_NAME_XC));
    }
    if two_sided {
        axis.ticks.push((le, "0".into(), 0));
        axis.leading = Some(le);
        let nose = TICKS.iter().position(|(v, _)| *v == NOSE_XC).unwrap();
        // The crossings of `v` nearest the leading edge, before and after it.
        let nearest = |of: &[f64]| {
            let before = of.iter().copied().filter(|s| *s < le).fold(None, |m: Option<f64>, s| Some(m.map_or(s, |m| m.max(s))));
            let after = of.iter().copied().filter(|s| *s > le).fold(None, |m: Option<f64>, s| Some(m.map_or(s, |m| m.min(s))));
            (before, after)
        };
        let (start, end) = (samples[0].0, samples[n - 1].0);
        let [first, nose, last] = match nearest(&crossings[nose]) {
            (Some(a), Some(b)) => [(start, a), (a, b), (b, end)],
            _ => [(start, le), (le, le), (le, end)],
        };
        let (half_before, half_after) = nearest(&halves);
        let anchors = [half_before.unwrap_or((first.0 + first.1) / 2.0), le, half_after.unwrap_or((last.0 + last.1) / 2.0)];
        let points: Vec<Vec2> = samples.iter().map(|s| s.1).collect();
        axis.clockwise = orientation(&points) < 0.0;
        axis.stretches = Some(if axis.clockwise { [last, nose, first] } else { [first, nose, last] });
        axis.anchors = Some(if axis.clockwise { [anchors[2], anchors[1], anchors[0]] } else { anchors });
    }
    axis
}

/// Points of `curves` on the stations' grid (station, point), every
/// fourth and each curve's last: what the station axis is read from.
fn curve_samples(stations: &Stations, curves: &[BSpline]) -> Vec<(f64, Vec2)> {
    stations
        .sections
        .iter()
        .zip(curves)
        .flat_map(|((t, s), c)| t.iter().zip(s).step_by(4).chain(t.last().zip(s.last())).map(|(u, s)| (*s, c.point(*u))).collect::<Vec<_>>())
        .collect()
}

/// The leading edge of fitted curves (station, point): the chain point
/// farthest from the trailing-edge midpoint, a tie never broken by the order
/// of the points ([`leading_edge`]).
fn leading_on_curves(curves: &[BSpline], stations: &Stations) -> (f64, Vec2) {
    if curves.is_empty() {
        return (0.0, Vec2::zeros());
    }
    let le = leading_edge(curves);
    (stations.station(le.section, le.parameter), le.point)
}

/// The leading edge of the data on its own (station, point), as the cut
/// places it ([`spline_airfoil_designer::geometry::leading_edge`]): the farthest
/// point from the trailing-edge midpoint, or, where points tie, the point
/// between them, at its distance along the line between its neighbours.
fn leading_on_data(data: &[Vec2], station: &[f64]) -> (f64, Vec2) {
    match spline_airfoil_designer::geometry::leading_edge(data) {
        Ok(Place::Point(i)) => (station[i], data[i]),
        Ok(Place::Inserted { after, point }) => {
            let (a, b) = ((point - data[after]).norm(), (data[after + 1] - point).norm());
            let t = if a + b > 0.0 { a / (a + b) } else { 0.5 };
            (station[after] + t * (station[after + 1] - station[after]), point)
        }
        Err(_) => (station.first().copied().unwrap_or(0.0), data.first().copied().unwrap_or_else(Vec2::zeros)),
    }
}

/// What a measurement is of: the profile's generation, the comb's
/// quantity, whether the curvature points are shown and whether the
/// curvature channel is.
type Key = (u64, Quantity, bool, bool);

/// What the trace measures of the profile's data and curves. The points
/// (their stations and deviations) anew with every curve; the shape (the
/// stations, the curvature's reference, the axis, the curvature points)
/// too, but while a fit runs at most ten times a second: between, a step's
/// feet are placed on the stations last measured, so the deviation keeps
/// the live rate and a step costs no more than its foot points.
struct Measured {
    /// What the points are of, and what the shape is of and when it was
    /// measured, in seconds of the window's clock ([`egui::InputState::time`]).
    key: Key,
    shape: Key,
    shaped: f64,
    /// Each data point's station (its foot on the curve, or along the
    /// data before a fit), deviation (outward positive, in chords; none
    /// before a fit) and x/c (along the chord, [`ChordFrame::along`]).
    station: Vec<f64>,
    deviation: Vec<f64>,
    x: Vec<f64>,
    /// The data's chord, which deviations are given in.
    frame: ChordFrame,
    /// The data points in station order.
    order: Vec<usize>,
    curves: Vec<BSpline>,
    stations: Option<Stations>,
    /// What a value of the quantity is multiplied by on a unit chord (with
    /// the sign it is shown with, [`shown_sign`]), and the compressed law's
    /// reference there.
    unit: f64,
    reference: f64,
    /// The data's own curvature on a unit chord, by point, signed as the
    /// curve's ([`data_curvature`]), and that chord. Of the data, not the
    /// shape: measured anew for new data where the shape is kept.
    data_kappa: Vec<(usize, f64)>,
    chord: ChordFrame,
    /// The curvature points: (section, station, κ on a unit chord) of each
    /// extremum, (section, station) of each inflection.
    extrema: Vec<(usize, f64, f64)>,
    inflections: Vec<(usize, f64)>,
    junctions: Vec<f64>,
    axis: Axis,
    /// The data on its own: no curve to measure against.
    data_only: bool,
}

impl Measured {
    /// Nothing measured yet, for `key`.
    fn empty(key: Key, x: Vec<f64>) -> Self {
        Measured {
            key,
            shape: key,
            shaped: 0.0,
            station: vec![],
            deviation: vec![],
            x,
            frame: ChordFrame::UNIT,
            order: vec![],
            curves: vec![],
            stations: None,
            unit: 1.0,
            reference: 1.0,
            data_kappa: vec![],
            chord: ChordFrame::UNIT,
            extrema: vec![],
            inflections: vec![],
            junctions: vec![],
            axis: Axis::default(),
            data_only: true,
        }
    }

    /// Whether the shape's tenth of a second is up at `now`.
    fn is_due(&self, now: f64) -> bool {
        now - self.shaped >= LIVE_SHAPE.as_secs_f64()
    }

    /// The profile's data and curves measured for `key` at `now`. While
    /// `live` (a fit runs, or a held key steps) the shape of `previous` is
    /// kept for up to a tenth of a second where it is of as many curves and
    /// the same choices; the points are always placed anew. Whether the
    /// shape was measured anew.
    fn of(plot: &mut MainPlot, key: Key, previous: Option<Measured>, live: bool, now: f64) -> (Self, bool) {
        let data = plot.data().to_vec();
        let n = data.len();
        let frame = ChordFrame::of(&data);
        let x: Vec<f64> = data.iter().map(|q| frame.along(*q)).collect();
        let curves = plot.curves().len();
        let feet = if curves == 0 { None } else { plot.feet().cloned().filter(|f| f.curve.len() == n) };
        let Some(feet) = feet else { return (Self { shaped: now, ..Self::of_data(&data, key, x, frame) }, true) };
        let same = |p: &Measured| (p.shape.1, p.shape.2, p.shape.3) == (key.1, key.2, key.3);
        let kept = previous.filter(|p| live && !p.data_only && same(p) && p.curves.len() == curves && !p.is_due(now));
        let fresh = kept.is_none();
        let mut m = kept.unwrap_or_else(|| Self { shaped: now, ..Self::shape_of(plot, key, x.clone()) });
        // The data's own curvature is the data's: a kept shape (a held key
        // steps to another airfoil, a fit runs) takes the new data's.
        if !fresh && key.3 {
            m.data_kappa = data_curvature(&data, chain_orientation(&m.curves), &m.chord);
        }
        m.key = key;
        m.x = x;
        m.frame = frame;
        let stations = m.stations.as_ref().expect("a curve's shape has stations");
        m.station = (0..n).map(|i| stations.station(feet.curve[i], feet.parameter[i])).collect();
        // The axis along the data's own chord, as the readout, the report
        // and the log give places: its "0" at the station of the data's
        // leading edge (the point farthest from their trailing-edge
        // midpoint, where a cut puts its junction), not at the curve's own
        // farthest point, which a fit places a little elsewhere.
        if n >= 3 {
            let (le, point) = leading_on_data(&data, &m.station);
            let trailing = (data[0] + data[n - 1]) / 2.0;
            m.axis = axis_on(&curve_samples(stations, &m.curves), le, point, trailing);
        }
        let sign = orientation(&data);
        m.deviation = feet.distance.iter().map(|d| frame.per_chord(d * sign)).collect();
        m.order = (0..n).collect();
        m.order.sort_by(|a, b| m.station[*a].total_cmp(&m.station[*b]));
        (m, fresh)
    }

    /// The shape of the profile's curves: the stations, the axis and the
    /// junctions; for the curvature channel (where it is shown) the
    /// reference (the comb's, where the comb has measured it), the data's
    /// own curvature and the curvature points.
    fn shape_of(plot: &MainPlot, key: Key, x: Vec<f64>) -> Self {
        Self::shape_of_curves(plot.curves().to_vec(), plot.data(), plot.comb_reference(), key, x)
    }

    /// [`Self::shape_of`] of `curves` and `data`, with the comb's chord and
    /// reference where the comb has measured them. The quantity is the
    /// comb's, sign included ([`shown_sign`], by the curves' orientation,
    /// the data's own curvature too): the trace and the comb show the same
    /// value at the same place, whichever end the points are listed from.
    fn shape_of_curves(curves: Vec<BSpline>, data: &[Vec2], comb: Option<(ChordFrame, f64)>, key: Key, x: Vec<f64>) -> Self {
        let (_, quantity, points_on, curvature) = key;
        let mut m = Self::empty(key, x);
        let stations = Stations::of_curves(&curves);
        let (chord, reference) = match comb {
            _ if !curvature => (ChordFrame::of_curves(&curves), 1.0),
            Some(measured) => measured,
            None => comb_reference(&curves, quantity),
        };
        let turning = chain_orientation(&curves);
        m.unit = if curvature { shown_sign(turning, quantity) } else { 1.0 } * chord.curvature_factor(quantity.order());
        m.reference = if reference.is_finite() && reference > 0.0 { reference } else { 1.0 };
        // The axis from the curve, sampled on the stations' grid; along
        // the data's own chord once the data are placed on it ([`Self::of`]).
        m.axis = axis_of(&curve_samples(&stations, &curves), leading_on_curves(&curves, &stations));
        m.junctions = stations.junctions();
        if curvature && points_on && quantity == Quantity::Curvature {
            let profile = CurvatureProfile::of(&curves);
            m.extrema = profile.extrema().into_iter().map(|(k, u, kappa)| (k, stations.station(k, u), kappa * m.unit)).collect();
            m.inflections = profile.inflections().into_iter().map(|(k, u)| (k, stations.station(k, u))).collect();
        }
        if curvature {
            m.data_kappa = data_curvature(data, turning, &chord);
        }
        m.chord = chord;
        m.stations = Some(stations);
        m.curves = curves;
        m.data_only = false;
        m
    }

    /// The data on its own (before a fit): the stations along it and its
    /// own curvature on a unit chord (of `frame`, the data's), its median
    /// the reference.
    fn of_data(data: &[Vec2], key: Key, x: Vec<f64>, frame: ChordFrame) -> Self {
        let mut m = Self::empty(key, x);
        m.frame = frame;
        m.chord = frame;
        m.station = polyline_stations(data);
        let samples: Vec<(f64, Vec2)> = m.station.iter().copied().zip(data.iter().copied()).collect();
        m.axis = axis_of(&samples, leading_on_data(data, &m.station));
        m.data_kappa = data_curvature(data, orientation(data), &frame);
        let mut sizes: Vec<f64> = m.data_kappa.iter().map(|(_, k)| k.abs()).collect();
        sizes.sort_by(f64::total_cmp);
        m.reference = sizes.get(sizes.len() / 2).copied().filter(|r| r.is_finite() && *r > 0.0).unwrap_or(1.0);
        m.order = (0..data.len()).collect();
        m.order.sort_by(|a, b| m.station[*a].total_cmp(&m.station[*b]));
        m
    }

    /// The value of the quantity on a unit chord at `station`.
    fn value_at(&self, station: f64, quantity: Quantity) -> Option<f64> {
        let (k, u) = self.stations.as_ref()?.parameter(station)?;
        comb_values(&self.curves[k], &[u], quantity).first().map(|v| v * self.unit)
    }

    /// The outline's x/c at `station`: the curve's, or the data's own
    /// before a fit.
    fn place_at(&self, station: f64) -> Option<f64> {
        match &self.stations {
            Some(stations) => stations.parameter(station).map(|(k, u)| self.frame.along(self.curves[k].point(u))),
            None => Some(interp(station, &self.station, &self.x)),
        }
    }

    /// Ticks as [`Axis::ticks`], at the listed x/c and the round ones of the
    /// stretch `lo..hi` drawn `width` wide, all found on the outline itself:
    /// between the axis's samples a zoom would show the two apart. The round
    /// ones' labels rank last. None at 0 on a two-sided outline: the leading
    /// edge has its own.
    fn ticks_near(&self, (lo, hi): (f64, f64), width: f32) -> Vec<(f64, String, usize)> {
        let at = (0..ROUND_SAMPLES).map(|i| lo + (hi - lo) * i as f64 / (ROUND_SAMPLES - 1) as f64);
        let places: Vec<(f64, f64)> = at.filter_map(|s| Some((s, self.place_at(s)?))).filter(|p| p.1.is_finite()).collect();
        let (min, max) = places.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p.1), h.max(p.1)));
        let mut values: Vec<(f64, String, usize)> = TICKS.iter().map(|(v, rank)| (*v, number(*v, "g"), *rank)).collect();
        for v in round_values(min, max, width) {
            let label = number(v, "g");
            if (v != 0.0 || self.axis.leading.is_none()) && values.iter().all(|t| t.1 != label) {
                values.push((v, label, usize::MAX));
            }
        }
        let on = |v: f64| places.windows(2).filter_map(move |w| crossing(w[0], w[1], v));
        values.iter().flat_map(|(v, label, rank)| on(*v).map(move |s| (s, label.clone(), *rank))).collect()
    }

    /// The curvature line over the stretch `lo..hi` drawn `width` wide: per
    /// section, (station, value on a unit chord), about two a pixel.
    fn line(&self, quantity: Quantity, (lo, hi): (f64, f64), width: f32) -> Vec<(usize, Vec<(f64, f64)>)> {
        let Some(stations) = &self.stations else { return vec![] };
        let mut out = vec![];
        for (k, (_, s)) in stations.sections.iter().enumerate() {
            let (a, b) = (s[0].max(lo), s[s.len() - 1].min(hi));
            if b <= a {
                continue;
            }
            let pixels = (b - a) / (hi - lo) * f64::from(width);
            let n = ((2.0 * pixels).ceil() as usize).clamp(2, 4000);
            let at: Vec<f64> = (0..n).map(|i| a + (b - a) * i as f64 / (n - 1) as f64).collect();
            let params: Vec<f64> = at.iter().map(|v| stations.parameter_in(k, *v)).collect();
            let values = comb_values(&self.curves[k], &params, quantity);
            out.push((k, at.into_iter().zip(values).map(|(s, v)| (s, v * self.unit)).filter(|(_, v)| v.is_finite()).collect()));
        }
        out
    }
}

/// The curvature line as last measured, and for what: the shape's
/// generation, the quantity, the stretch in view and the width.
struct Sampled {
    key: (u64, Quantity, u64, u64, u32),
    line: Vec<(usize, Vec<(f64, f64)>)>,
}

/// A compared run in the trace: its signed deviations through the data
/// points' stations (in station order) and its curvature on a unit chord
/// along them, each data point's foot on its curves mapped onto the shown
/// run's station of that point.
struct ComparedLines {
    deviation: Vec<(f64, f64)>,
    curvature: Vec<(f64, f64)>,
}

/// Curvature samples between two neighbouring data points of a compared run.
const COMPARED_STEPS: usize = 8;

impl ComparedLines {
    /// `run` beside the shown curve `m`, its curvature `values`
    /// ([`values_of`]) placed on the stations of that curve.
    fn of(run: &crate::plots::ComparedRun, m: &Measured, values: &[(usize, f64, f64)]) -> Self {
        let n = m.station.len();
        let has = run.feet.len() == n && run.deviation.len() == n;
        let deviation = if has { m.order.iter().map(|&i| (m.station[i], m.frame.per_chord(run.deviation[i]))).collect() } else { vec![] };
        let at = |k: usize, f: f64| {
            let s = m.station[m.order[k]];
            m.order.get(k + 1).map_or(s, |&j| s + (m.station[j] - s) * f)
        };
        let curvature = values.iter().map(|&(k, f, v)| (at(k, f), v * m.unit)).collect();
        ComparedLines { deviation, curvature }
    }
}

/// The quantity along a compared run's curves from data point to data point
/// in station `order`: (place in the order, share of the way to the next
/// point, value in the units of the points). None where it is not measured
/// against those points.
fn values_of(run: &crate::plots::ComparedRun, order: &[usize], quantity: Quantity) -> Vec<(usize, f64, f64)> {
    if run.feet.len() != order.len() {
        return vec![];
    }
    let mut places: Vec<(usize, f64, usize, f64)> = vec![];
    for (k, &i) in order.iter().enumerate() {
        let (c, u) = run.feet[i];
        // Within one section, the stretch to the next; across a junction
        // and at the end, the point alone.
        match order.get(k + 1).map(|&j| run.feet[j]).filter(|next| next.0 == c) {
            Some((_, v)) => places.extend((0..COMPARED_STEPS).map(|s| s as f64 / COMPARED_STEPS as f64).map(|f| (k, f, c, u + (v - u) * f))),
            None => places.push((k, 0.0, c, u)),
        }
    }
    places
        .into_iter()
        .filter_map(|(k, f, c, u)| Some((k, f, comb_values(run.curves.get(c)?, &[u], quantity)[0])))
        .filter(|p| p.2.is_finite())
        .collect()
}

/// The compared runs' values ([`values_of`]), and what they were measured
/// for: the runs, the order of the data points and the quantity. The same
/// while the weights of a mix of them change.
struct ComparedValues {
    of: std::rc::Rc<Vec<crate::plots::ComparedRun>>,
    order: Vec<usize>,
    quantity: Quantity,
    runs: Vec<Vec<(usize, f64, f64)>>,
}

/// A glide of the stretch in view.
struct Glide {
    lo: crate::motion::GlideAxis,
    hi: crate::motion::GlideAxis,
    to: (f64, f64),
}

/// The probe: the one place along the outline that the profile, the
/// trace and the Points table show together. It stands at a data point:
/// the one under the pointer in any of the three, or the one pinned there
/// by a click (until a blank click or Esc). A pin keeps its station, the
/// place along the outline (0 to 1) as the trace measures it, and stands
/// at the data point nearest to it in whichever run is shown, so a place
/// can be compared from run to run.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Probe {
    /// The pinned data point and its station (none until the trace has
    /// measured it).
    pub pin: Option<(usize, Option<f64>)>,
    /// The data point under the pointer on the last frame.
    pub hover: Option<usize>,
    /// The same on this frame so far.
    hovering: Option<usize>,
    /// An explicit point action, consumed once by the app after drawing.
    selection: Option<ProbeSelection>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProbeSelection {
    Point(usize),
    Clear,
}

impl Probe {
    /// The data point it shows: the pinned one, else the one under the
    /// pointer (this frame's where it is known yet).
    pub fn shown(&self) -> Option<usize> {
        self.pin.map(|p| p.0).or(self.hovering).or(self.hover)
    }

    pub fn pinned(&self) -> Option<usize> {
        self.pin.map(|p| p.0)
    }

    /// The pointer is over data point `i` (in the profile, the trace or
    /// the Points table).
    pub fn hovered(&mut self, i: usize) {
        self.hovering = Some(i);
    }

    /// The frame is drawn: what was under the pointer is the hover.
    pub fn settle(&mut self) {
        self.hover = self.hovering.take();
    }

    /// A plot click or a keyboard step also selects a whole row. Table
    /// clicks set the pin directly, preserving the cells selected there.
    pub fn choose(&mut self, at: Option<(usize, Option<f64>)>) {
        self.pin = at;
        self.selection = Some(at.map_or(ProbeSelection::Clear, |(i, _)| ProbeSelection::Point(i)));
    }

    pub fn take_selection(&mut self) -> Option<ProbeSelection> {
        self.selection.take()
    }
}

/// The trace's state.
pub struct Trace {
    /// The channels chosen in View > Trace, and the one chosen last (the
    /// one a short sheet keeps).
    pub deviation: bool,
    pub curvature: bool,
    pub last: Channel,
    /// With a fit: also draw the data's own curvature.
    pub data_curvature: bool,
    /// The stretch of the outline in view, 0 to 1.
    view: (f64, f64),
    glide: Option<Glide>,
    /// Where the context menu was opened: its station.
    menu_at: Option<f64>,
    measured: Option<Measured>,
    sampled: Option<Sampled>,
    /// The compared runs' lines, and what they were measured for: the
    /// compared runs, the points (with the quantity) and the shape.
    compared: Option<((usize, Key, Key), Vec<ComparedLines>)>,
    compared_values: Option<ComparedValues>,
    /// How often the outline's shape was measured (the tests read it).
    pub shapes: usize,
    way: Option<Way>,
    pub drawn: Drawn,
}

impl Default for Trace {
    fn default() -> Self {
        Trace {
            deviation: true,
            curvature: true,
            last: Channel::Deviation,
            data_curvature: false,
            view: (0.0, 1.0),
            glide: None,
            menu_at: None,
            measured: None,
            sampled: None,
            compared: None,
            compared_values: None,
            shapes: 0,
            way: None,
            drawn: Drawn::default(),
        }
    }
}

/// `(lo, hi)` moved into 0 to 1, as wide as it is (at most 1, at least the
/// least span).
fn clamp_view((lo, hi): (f64, f64)) -> (f64, f64) {
    let span = (hi - lo).clamp(LEAST_SPAN, 1.0);
    let lo = lo.clamp(0.0, 1.0 - span);
    (lo, lo + span)
}

/// The stretch `(a, b)` zoomed by `factor` about the station `at`, which
/// stays where it is: in as far as the least span, where a longer way in
/// would end beside it ([`clamp_view`]).
fn zoomed((a, b): (f64, f64), at: f64, factor: f64) -> (f64, f64) {
    let factor = factor.min((b - a) / LEAST_SPAN);
    (at - (at - a) / factor, at + (b - at) / factor)
}

/// Where an upright line `width` points wide is centred to fill whole
/// pixels at `x`: on a pixel's middle, one of an even width between two.
fn on_pixels(x: f32, width: f32) -> f32 {
    x.round() + if width % 2.0 == 0.0 { 0.0 } else { 0.5 }
}

impl Trace {
    /// Whether the shape drawn is the one measured for the curves shown,
    /// not one kept from an earlier run (the tests read it).
    #[cfg(test)]
    pub fn shape_is_current(&self) -> bool {
        self.measured.as_ref().is_some_and(|m| m.shape == m.key)
    }

    /// Whether the compared runs' lines stand on the stations of the shape
    /// drawn (the tests read it).
    #[cfg(test)]
    pub fn compared_is_current(&self) -> bool {
        let (Some(m), Some(values), Some((_, lines))) = (&self.measured, &self.compared_values, &self.compared) else { return false };
        values.of.iter().zip(&values.runs).zip(lines).all(|((run, values), line)| {
            let fresh = ComparedLines::of(run, m, values);
            fresh.deviation == line.deviation && fresh.curvature == line.curvature
        })
    }

    /// The channels wanted, top to bottom.
    pub fn wanted(&self) -> Vec<Channel> {
        Channel::ALL.into_iter().filter(|c| self.is_on(*c)).collect()
    }

    pub fn is_on(&self, channel: Channel) -> bool {
        match channel {
            Channel::Deviation => self.deviation,
            Channel::Curvature => self.curvature,
        }
    }

    /// Turns a channel on or off in View > Trace; one turned on is the
    /// one chosen last.
    pub fn set(&mut self, channel: Channel, on: bool) {
        match channel {
            Channel::Deviation => self.deviation = on,
            Channel::Curvature => self.curvature = on,
        }
        if on {
            self.last = channel;
        }
    }

    /// The stretch in view, or the one a glide is heading for.
    fn target(&self) -> (f64, f64) {
        self.glide.as_ref().map_or(self.view, |g| g.to)
    }

    /// Whether the trace shows less than the whole outline.
    pub fn zoomed(&self) -> bool {
        let (lo, hi) = self.target();
        lo > 1e-9 || hi < 1.0 - 1e-9
    }

    /// Glides to the stretch `to` over `motion_ms` (at once at 0).
    fn go(&mut self, to: (f64, f64), motion_ms: u64) {
        let to = clamp_view(to);
        if motion_ms == 0 {
            self.view = to;
            self.glide = None;
        } else if let Some(g) = &mut self.glide {
            g.lo.push(to.0 - g.to.0);
            g.hi.push(to.1 - g.to.1);
            g.to = to;
        } else {
            let mut lo = crate::motion::GlideAxis::default();
            let mut hi = crate::motion::GlideAxis::default();
            lo.push(to.0 - self.view.0);
            hi.push(to.1 - self.view.1);
            if lo.active() || hi.active() {
                self.glide = Some(Glide { lo, hi, to });
            }
        }
    }

    /// Takes the stretch in view along to `station` where it lies outside:
    /// as wide as it is, just far enough to hold it a twentieth of the
    /// width inside, less only at an end of the outline.
    fn follow(&mut self, station: f64, motion_ms: u64) {
        let (lo, hi) = self.target();
        let inside = (hi - lo) / 20.0;
        let by = if station < lo {
            station - inside - lo
        } else if station > hi {
            station + inside - hi
        } else {
            return;
        };
        self.go((lo + by, hi + by), motion_ms);
    }

    /// The stretch in view (or that a glide heads for), to put back.
    pub fn view_back(&self) -> (f64, f64) {
        self.target()
    }

    /// Puts back a stretch [`Self::view_back`] took.
    pub fn put_back(&mut self, stretch: (f64, f64), motion_ms: u64) {
        self.go(stretch, motion_ms);
    }

    /// Glides to the stretch of the outline round data point `i` whose data
    /// points are all among `points` (stations as last measured), with a
    /// point's spacing round it; nothing where `i` is not measured. Points
    /// of the other side, near a thin trailing edge, lie at the other end
    /// of the axis and are left out.
    pub fn zoom_to_points(&mut self, i: usize, points: &[usize], motion_ms: u64) {
        let Some(m) = &self.measured else { return };
        let Some(at) = m.order.iter().position(|j| *j == i) else { return };
        let inside: std::collections::HashSet<usize> = points.iter().copied().collect();
        let within = |k: &usize| inside.contains(&m.order[*k]);
        let first = (0..at).rev().take_while(within).last().unwrap_or(at);
        let last = (at + 1..m.order.len()).take_while(within).last().unwrap_or(at);
        let (lo, hi) = (m.station[m.order[first]], m.station[m.order[last]]);
        let pad = (1.0 / m.station.len().max(1) as f64).max((hi - lo) * 0.05);
        self.go((lo - pad, hi + pad), motion_ms);
    }

    /// Zoom preset `k`: 0 the whole outline, 1 to 3 the upper side, the
    /// nose and the lower side (where the outline has sides).
    pub fn preset(&mut self, k: usize, motion_ms: u64) {
        let stretch = match k {
            0 => Some((0.0, 1.0)),
            _ => self.measured.as_ref().and_then(|m| m.axis.stretches).and_then(|s| s.get(k - 1).copied()),
        };
        if let Some((a, b)) = stretch.filter(|(a, b)| b > a) {
            self.go((a, b), motion_ms);
        }
    }

    fn step(&mut self, ctx: &egui::Context, motion_ms: u64) {
        let Some(g) = &mut self.glide else { return };
        let dt = crate::motion::step_dt(ctx, g.lo.fresh() || g.hi.fresh());
        let settle = crate::motion::STRETCH_SETTLE * (g.to.1 - g.to.0);
        let d0 = g.lo.advance(dt, motion_ms, settle);
        let d1 = g.hi.advance(dt, motion_ms, settle);
        if g.lo.active() || g.hi.active() {
            self.view = clamp_view((self.view.0 + d0, self.view.1 + d1));
            ctx.request_repaint();
        } else {
            self.view = g.to;
            self.glide = None;
        }
    }

    /// The data point next to `i` in station order, `by` steps on.
    fn neighbour(&self, i: Option<usize>, by: isize) -> Option<usize> {
        let order = &self.measured.as_ref()?.order;
        let at = i.and_then(|i| order.iter().position(|j| *j == i));
        let k = match at {
            Some(k) => (k as isize + by).clamp(0, order.len() as isize - 1) as usize,
            None if by < 0 => order.len().checked_sub(1)?,
            None => 0,
        };
        order.get(k).copied()
    }

    /// The trace is not drawn (hidden, in another tab, or no room). A
    /// pinned probe stays: the profile and the Points table still show it.
    pub fn hide(&mut self) {
        (self.drawn, self.way) = (Drawn::default(), None);
    }

    /// Data point `i`'s station, where the trace has measured the curve
    /// on the profile now.
    pub fn station_of(&self, i: usize, plot: &MainPlot) -> Option<f64> {
        self.measured.as_ref().filter(|m| m.key.0 == plot.generation()).and_then(|m| m.station.get(i).copied())
    }

    /// The compared run whose line the last frame drew nearest `at` within
    /// reach, as on the profile: the shown run's own marks win where they are
    /// as near (within the tie).
    fn compared_at(&self, at: Pos2) -> Option<usize> {
        let reach = |line: &Vec<Pos2>| line.windows(2).map(|w| nearest_on_segment(at, w[0], w[1]).distance(at)).fold(f32::INFINITY, f32::min);
        let here = self.drawn.compared.iter().filter(|(_, area, _)| area.contains(at));
        let (k, near) = here.map(|(k, _, line)| (*k, reach(line))).min_by(|a, b| a.1.total_cmp(&b.1))?;
        let tips = self.drawn.tips.iter().map(|q| q.distance(at));
        let own = tips.chain(self.drawn.curve.iter().map(reach)).fold(f32::INFINITY, f32::min);
        (near <= size::HOVER_POINT && near + size::HOVER_TIE < own).then_some(k)
    }

    /// The data point nearest to `station`, of the measured curve.
    fn nearest(&self, station: f64) -> Option<usize> {
        let m = self.measured.as_ref()?;
        m.order.iter().copied().min_by(|a, b| (m.station[*a] - station).abs().total_cmp(&(m.station[*b] - station).abs()))
    }

    /// Even with the trace folded, the profile and table need the
    /// nearest point when a pinned station moves to a different curve.
    pub fn measure(&mut self, ui: &Ui, plot: &mut MainPlot, probe: &mut Probe, fitting: bool, curvature: bool) {
        let quantity = plot.comb.quantity;
        let key = (plot.generation(), quantity, plot.show_extrema, curvature);
        // Measured anew with every curve; a shape kept while a fit runs, or
        // while a held key steps through the runs (a key repeating comes
        // faster than a shape is measured), is measured anew once its tenth
        // of a second is up, and so after the key is let go.
        let held = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, repeat: true, .. })));
        let now = ui.input(|i| i.time);
        let shape_due = self.measured.as_ref().is_some_and(|m| m.shape != key && m.is_due(now));
        if self.measured.as_ref().is_none_or(|m| m.key != key) || shape_due {
            let (fresh, shaped) = Measured::of(plot, key, self.measured.take(), fitting || held, now);
            self.shapes += usize::from(shaped);
            self.measured = Some(fresh);
        }
        // A pin stands at the data point nearest its station in the curve
        // shown; one pinned before its station was measured takes its
        // point's.
        probe.pin = match probe.pin {
            // Several points can share a foot. Keep the chosen row when
            // it is already exactly at the station.
            Some((i, Some(s))) if self.station_of(i, plot) == Some(s) => probe.pin,
            Some((_, Some(station))) => self.nearest(station).map(|i| (i, Some(station))),
            Some((i, None)) => self.measured.as_ref().and_then(|m| m.station.get(i)).map(|s| (i, Some(*s))),
            None => None,
        };
        if self.measured.as_ref().is_some_and(|m| m.shape != m.key) {
            ui.ctx().request_repaint_after(LIVE_SHAPE);
        }
    }

    /// Draws the trace in `rect` with `channels`, reading the profile's
    /// data and curves, and handles the pointer and the keys. The profile
    /// rings the point the hairline stands at. Whether "Show this place on
    /// the profile" was chosen, or Enter for the pinned point (the profile
    /// then shows it).
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        rect: Rect,
        channels: &[(Channel, f32)],
        plot: &mut MainPlot,
        probe: &mut Probe,
        facts: &TraceFacts,
        motion_ms: u64,
    ) -> bool {
        // The plot areas share the profile's gutters; a trace narrower
        // than them (a narrow page in the browser) is not drawn.
        let [_, right, _, _] = size::PROFILE_GUTTER;
        let left = plot.left_gutter();
        let (x0, x1) = (rect.left() + left, rect.right() - right);
        if !plot.has_data() || channels.is_empty() || x1 - x0 < 1.0 {
            ui.painter_at(rect).rect_filled(rect, 0.0, p.sheet);
            self.hide();
            return false;
        }
        let id = egui::Id::unique("trace");
        let background = ui.interact(rect, id.with("background"), Sense::CLICK);
        let mut drawn = Drawn { id: Some(id), rect: Some(rect), ..Drawn::default() };
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, p.sheet);
        let fitting = facts.state == State::Fitting;
        let quantity = plot.comb.quantity;
        let curvature = channels.iter().any(|c| c.0 == Channel::Curvature);
        self.measure(ui, plot, probe, fitting || facts.live, curvature);
        // A curve that goes to its place takes the trace along, from what
        // the last frame showed.
        self.way = plot.on_its_way().map(|(start, at)| match self.way.take() {
            Some(way) if way.start == start => Way { at, ..way },
            _ => Way { start, at, from: std::mem::take(&mut self.drawn.shown) },
        });
        // The rectangles: each channel's title line and plot area, then the
        // axis row.
        let mut y = rect.top();
        for (channel, h) in channels {
            let title = Rect::from_min_max(Pos2::new(rect.left(), y), Pos2::new(rect.right(), y + size::TRACE_TITLE));
            let area = Rect::from_min_max(Pos2::new(x0, title.bottom()), Pos2::new(x1, y + h));
            drawn.channels.push((*channel, title, area));
            y += h;
        }
        let axis = Rect::from_min_max(Pos2::new(rect.left(), y), Pos2::new(rect.right(), rect.bottom()));
        drawn.axis = Some(axis);
        let body = Rect::from_min_max(Pos2::new(x0, rect.top()), Pos2::new(x1, axis.top()));
        // The pointer: hover, click, drag, wheel and the keys.
        // Over the plot areas only: the gutters stay clear of the settings
        // column's resize edge.
        let response = ui.interact(body, id, Sense::click_and_drag());
        let width = x1 - x0;
        let (lo, hi) = self.view;
        let station_at = |x: f32| lo + f64::from((x.clamp(x0, x1) - x0) / width) * (hi - lo);
        let touch = crate::widgets::touch_gesture(ui, body);
        if response.hovered() || ui.rect_contains_pointer(axis) {
            let notches = crate::widgets::wheel_notches(ui.ctx());
            if notches != 0.0 {
                let at = ui.ctx().input(|i| i.pointer.hover_pos()).map_or((lo + hi) / 2.0, |q| station_at(q.x));
                let factor = crate::widgets::wheel_log_zoom(notches).exp();
                self.go(zoomed(self.target(), at, factor), motion_ms);
                crate::motion::cancel_scroll(ui.ctx(), true);
            }
            if touch.is_none() {
                let dx = crate::widgets::wheel_pan(ui.ctx());
                if dx != 0.0 {
                    let pan = |(a, b): (f64, f64)| {
                        let shift = -f64::from(dx / width) * (b - a);
                        clamp_view((a + shift, b + shift))
                    };
                    let old_view = self.view;
                    self.view = pan(self.view);
                    if let Some(g) = &mut self.glide {
                        let old_to = g.to;
                        g.to = pan(g.to);
                        g.lo.shift_remaining((g.to.0 - old_to.0) - (self.view.0 - old_view.0));
                        g.hi.shift_remaining((g.to.1 - old_to.1) - (self.view.1 - old_view.1));
                    }
                }
            }
        }
        if let Some((pos, factor)) = crate::widgets::pinch(&response, touch) {
            let at = station_at(pos.x);
            self.go(zoomed((lo, hi), at, f64::from(factor)), 0);
        }
        if response.dragged_by(egui::PointerButton::Primary) && touch.is_none() {
            let dx = f64::from(response.drag_delta().x);
            let span = hi - lo;
            self.glide = None;
            self.view = clamp_view((lo - dx / f64::from(width) * span, hi - dx / f64::from(width) * span));
        }
        if response.double_clicked() {
            self.go((0.0, 1.0), motion_ms);
        }
        self.step(ui.ctx(), motion_ms);
        let measured = self.measured.as_ref().expect("measured above");
        let (lo, hi) = self.view;
        let to_x = |s: f64| x0 + ((s - lo) / (hi - lo)) as f32 * width;
        let nearest = |x: f32| self.nearest(lo + f64::from((x - x0) / width) * (hi - lo));
        let hovered = response.hover_pos().filter(|q| body.contains(*q)).and_then(|q| nearest(q.x));
        if let Some(i) = hovered {
            probe.hovered(i);
        }
        let at_station = |i: usize| (i, measured.station.get(i).copied());
        // A compared run's line under the pointer says whose it is, and a
        // click there shows that run (a mix's source is no run to show).
        drawn.compared_hover = pointed_at(&response).and_then(|at| self.compared_at(at)).filter(|k| *k < plot.compared.len());
        if let Some(k) = drawn.compared_hover {
            response.clone().on_hover_text_at_pointer(&plot.compared[k].tooltip);
            if !plot.compared_as_sources {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                // Not on Enter, which egui takes for a click too: it is the
                // pinned point's below.
                drawn.compared_clicked = Some(k).filter(|_| response.clicked_by(egui::PointerButton::Primary));
            }
        }
        let ink = drawn.compared_hover.or(plot.compared_ink);
        if response.clicked() {
            response.request_focus();
            if let Some(pos) = response.interact_pointer_pos().filter(|_| drawn.compared_clicked.is_none()) {
                probe.choose(nearest(pos.x).map(at_station));
            }
        }
        if response.secondary_clicked() {
            self.menu_at = response.interact_pointer_pos().map(|q| station_at(q.x));
        }
        let mut show_on_profile = None;
        if let Some(at) = self.menu_at {
            show_on_profile = menu::popup(egui::Popup::context_menu(&response), p, || Menu::new().item(show_on_profile_label(), "Enter", at)).and_then(|s| self.nearest(s));
        }
        // The keys, while the trace has them (F6). Esc lets go of a pinned
        // hairline (egui keeps the focus for it then); with nothing
        // pinned it leaves the trace, as from any widget.
        let mut preset = None;
        if response.has_focus() {
            let escape = probe.pin.is_some() && !facts.popup_open;
            let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: false, escape, ..Default::default() };
            ui.ctx().memory_mut(|m| m.set_focus_lock_filter(id, arrows));
            let key = |k: egui::Key| ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
            let from = probe.pinned().or(hovered);
            let mut step = None;
            if key(egui::Key::ArrowLeft) {
                step = Some(self.neighbour(from, -1));
            }
            if key(egui::Key::ArrowRight) {
                step = Some(self.neighbour(from, 1));
            }
            if key(egui::Key::Home) {
                step = Some(self.neighbour(None, 1));
            }
            if key(egui::Key::End) {
                step = Some(self.neighbour(None, -1));
            }
            if let Some(to) = step {
                probe.choose(to.map(at_station));
                if let Some(station) = to.map(|i| measured.station[i]) {
                    self.follow(station, motion_ms);
                    ui.ctx().request_repaint();
                }
            }
            for (k, digit) in [egui::Key::Num0, egui::Key::Num1, egui::Key::Num2, egui::Key::Num3].into_iter().enumerate() {
                if key(digit) {
                    preset = Some(k);
                }
            }
            if !facts.popup_open && probe.pinned().is_some() && key(egui::Key::Enter) {
                show_on_profile = probe.pinned();
            }
            if probe.pin.is_some() && !facts.popup_open && key(egui::Key::Escape) {
                probe.choose(None);
            }
        }
        let measured = self.measured.as_ref().expect("measured above");
        // The curvature line, measured anew for the stretch in view and
        // with the shape (at most ten times a second while a fit runs).
        let line_key = (measured.shape.0, quantity, lo.to_bits(), hi.to_bits(), width as u32);
        if !curvature {
            self.sampled = None;
        } else if self.sampled.as_ref().is_none_or(|s| s.key != line_key) {
            self.sampled = Some(Sampled { key: line_key, line: measured.line(quantity, (lo, hi), width) });
        }
        // The compared runs' lines, measured anew with them or the shape.
        // (A mix's, while the profile shows them.)
        let compared_key = (std::rc::Rc::as_ptr(&plot.compared) as usize, measured.key, measured.shape);
        if plot.compared.is_empty() || !plot.show_compared {
            (self.compared, self.compared_values) = (None, None);
        } else if self.compared.as_ref().is_none_or(|(k, _)| *k != compared_key) {
            // (Before a fit there is no curve to set theirs beside.)
            let order: &[usize] = if measured.data_only { &[] } else { &measured.order };
            let same = |v: &ComparedValues| std::rc::Rc::ptr_eq(&v.of, &plot.compared) && v.quantity == quantity && v.order == order;
            let values = self.compared_values.take().filter(same).unwrap_or_else(|| ComparedValues {
                of: plot.compared.clone(),
                order: order.to_vec(),
                quantity,
                runs: plot.compared.iter().map(|run| values_of(run, order, quantity)).collect(),
            });
            let lines = plot.compared.iter().zip(&values.runs).map(|(run, values)| ComparedLines::of(run, measured, values)).collect();
            self.compared_values = Some(values);
            self.compared = Some((compared_key, lines));
        }
        let line = self.sampled.as_ref().map(|s| s.line.as_slice()).unwrap_or_default();
        // A pinned hairline stays where it is pinned; else it follows the
        // pointer (here, or on the profile or the Points table).
        let shown = probe.shown();
        let cancelled = facts.state == State::Cancelled;
        let failed = facts.state == State::Failed;
        let provisional = fitting || cancelled;
        // Before a fit the data's own curvature is the one quantity there
        // is to show.
        let quantity = if measured.data_only { Quantity::Curvature } else { quantity };
        drawn.quantity = quantity;
        drawn.generation = measured.key.0;
        let font = FontId::proportional(typeface::MICRO);
        // The title lines and the channels. The junctions' chips stand in
        // the curvature channel's title line (else the deviation's); no
        // junction shows through a mix's one line where only the deviation
        // is on.
        let junctions = !measured.data_only && !failed && (curvature || !facts.of_mix);
        let chips = if curvature { Channel::Curvature } else { Channel::Deviation };
        let mut lines: Vec<TitleLine> = vec![];
        let mut title_tip = None;
        for (channel, title, area) in drawn.channels.clone() {
            let clipped = painter.with_clip_rect(area.expand2(EVec2::new(0.0, 1.0)));
            match channel {
                Channel::Deviation => {
                    let text = deviation_title(facts.state);
                    let at = painter.text(Pos2::new(x0, title.center().y), Align2::LEFT_CENTER, text, font.clone(), p.pencil);
                    drawn.titles.push(text.into());
                    title_tip = Some(at);
                    lines.push(TitleLine::new(at.right() + size::LABEL_GAP, x1));
                    let line = lines.last_mut().unwrap();
                    if failed {
                        message(ui, p, area, failed_line(), &mut drawn);
                        continue;
                    }
                    if measured.data_only && !fitting {
                        let line = if facts.has_runs { crate::i18n::s("plots-trace-no-run") } else { not_fitted() };
                        message(ui, p, area, line, &mut drawn);
                        continue;
                    }
                    if facts.of_mix {
                        message(ui, p, area, mix_line(), &mut drawn);
                        continue;
                    }
                    if junctions && chips == channel {
                        paint_chips(ui, &painter, p, (title, line), measured, facts, &to_x, (lo, hi), &mut drawn);
                    }
                    self.paint_deviation(&painter, &clipped, p, (title, area, line), measured, facts, (ink, plot.compared_as_sources), to_x, &mut drawn);
                }
                Channel::Curvature => {
                    let text = quantity.name();
                    let at = painter.text(Pos2::new(x0, title.center().y), Align2::LEFT_CENTER, text, font.clone(), p.pencil);
                    drawn.titles.push(text.into());
                    lines.push(TitleLine::new(at.right() + size::GLYPH + size::LABEL_GAP, x1));
                    let title_line = lines.last_mut().unwrap();
                    // With a curve the title chooses the quantity, the
                    // comb's: changing it here changes both.
                    if !measured.data_only && !failed {
                        if let Some(chosen) = quantity_menu(ui, p, id, title, at, quantity) {
                            plot.comb.quantity = chosen;
                            if plot.comb_on {
                                plot.refresh_comb();
                            }
                            ui.ctx().request_repaint();
                        }
                    }
                    if junctions {
                        paint_chips(ui, &painter, p, (title, title_line), measured, facts, &to_x, (lo, hi), &mut drawn);
                    }
                    let compressed = painter.layout_no_wrap(crate::i18n::s("plots-trace-compressed-scale").into(), font.clone(), p.pencil);
                    if let Some(left) = title_line.place(x1, compressed.size().x) {
                        let at = Rect::from_min_size(Pos2::new(left, title.center().y - compressed.size().y / 2.0), compressed.size());
                        painter.galley(at.min, compressed, p.pencil);
                        drawn.compressed = Some(at);
                    }
                    if failed {
                        message(ui, p, area, failed_line(), &mut drawn);
                        continue;
                    }
                    let dots = measured.data_only || (self.data_curvature && quantity == Quantity::Curvature);
                    let compared: Vec<&[(f64, f64)]> = self.compared.iter().flat_map(|(_, l)| l.iter().map(|l| l.curvature.as_slice())).collect();
                    let compared = (compared.as_slice(), (ink, plot.compared_as_sources));
                    paint_curvature(&painter, &clipped, p, area, measured, (line, compared), dots, provisional, (lo, hi), to_x, self.way.as_ref(), &mut drawn);
                }
            }
        }
        // The deviation's title says what the channel shows, and the
        // legend entries its line had no room for.
        if let Some(at) = title_tip {
            let mut tip = deviation_tip().to_string();
            if !drawn.legend_dropped.is_empty() {
                // Each entry after the first as a clause (English lowers its
                // first letter; German keeps its nouns capitalised).
                let dropped: Vec<String> =
                    drawn.legend_dropped.iter().enumerate().map(|(k, t)| if k == 0 { t.clone() } else { crate::i18n::clause(t) }).collect();
                tip += &format!(" {}.", dropped.join("; "));
            }
            let r = ui.interact(at, id.with("deviation_title"), Sense::hover());
            r.on_hover_text(tip);
        }
        // The junctions: a line through both channels, over their marks, in
        // the edge grey, apart from the data points' stems in pencil.
        if junctions {
            for s in measured.junctions.iter().filter(|s| (lo..=hi).contains(*s)) {
                upright(&painter, &drawn, to_x(*s), p.edge);
            }
        }
        // The axis row.
        if let Some(k) = self.paint_axis(ui, &painter, p, axis, (x0, x1), to_x, &mut drawn) {
            preset = Some(k);
        }
        // The hairline and its readout; pinned, a triangle on the station
        // axis points down to it, and the pointer's place elsewhere is a
        // pencil hairline.
        let in_view = |i: &usize| measured.station.get(*i).is_some_and(|s| (lo..=hi).contains(s));
        // The table's selected set is shared with the profile. A range
        // keeps its cells and shows each of its stations, with one active
        // pinned hairline for the keyboard and readout.
        for &i in facts.selected_points.iter().filter(|i| in_view(i)) {
            #[cfg(test)]
            drawn.selected_stations.push((i, to_x(measured.station[i]).round() + 0.5));
            if shown != Some(i) {
                upright(&painter, &drawn, to_x(measured.station[i]), p.ink);
            }
        }
        if let Some(i) = hovered.filter(|i| probe.pinned().is_some_and(|pin| pin != *i)).filter(in_view) {
            drawn.pointer_line = Some(upright(&painter, &drawn, to_x(measured.station[i]), p.pencil));
        }
        if let Some(i) = shown.filter(in_view) {
            let x = upright(&painter, &drawn, to_x(measured.station[i]), p.ink);
            drawn.hairline = Some(x);
            if probe.pinned() == Some(i) {
                let [w, h] = size::PROBE_TRIANGLE;
                let tip = Pos2::new(x, axis.top());
                let triangle = vec![tip, Pos2::new(x - w / 2.0, tip.y - h), Pos2::new(x + w / 2.0, tip.y - h)];
                painter.add(egui::Shape::convex_polygon(triangle, p.ink, Stroke::NONE));
                drawn.pin = Some(Rect::from_min_max(Pos2::new(x - w / 2.0, tip.y - h), Pos2::new(x + w / 2.0, tip.y)));
            }
            let side = measured.axis.side_key(measured.station[i]);
            // After a failed fit only the place: there is nothing to
            // measure.
            let mut parts = vec![];
            if let Some(d) = measured.deviation.get(i).filter(|_| !failed && !facts.of_mix) {
                let d = resolved_deviation(*d);
                let sign = if d > 0.0 { "+" } else { "" };
                let value = format!("{sign}{}", jump_text(d, ".2e"));
                parts.push(crate::i18n::tf("plots-trace-readout-deviation", &[("value", value.into())]));
            }
            let value = if failed {
                None
            } else if measured.data_only {
                measured.data_kappa.iter().find(|(j, _)| *j == i).map(|(_, k)| *k)
            } else {
                measured.value_at(measured.station[i], quantity)
            };
            if let Some(v) = value {
                parts.push(format!("{} {}", quantity.symbol(), number(v, ".2g")));
            }
            let place = crate::i18n::tf("plots-trace-place", &[("x", fixed(measured.x[i], 3).into()), ("side", side.into())]);
            let text = if parts.is_empty() { place } else { format!("{place}: {}", parts.join("; ")) };
            let galley = painter.layout_no_wrap(text.clone(), font.clone(), p.ink);
            let box_size = crate::widgets::halo_size(&galley);
            // In the first title line, over the hairline or as near it as
            // the words there leave room, so it covers no stem; else beside
            // the hairline at the channel's top or its bottom, where it
            // covers the fewer tips (and not the worst point's tag).
            let (_, title, area) = drawn.channels[0];
            let tag = match lines[0].place(x - box_size.x / 2.0, box_size.x) {
                Some(left) => Rect::from_min_size(Pos2::new(left, title.center().y - box_size.y / 2.0), box_size),
                None => {
                    let fits_right = x + size::CONTROL_GAP + box_size.x <= x1;
                    let left = if fits_right { x + size::CONTROL_GAP } else { (x - size::CONTROL_GAP - box_size.x).max(rect.left()) };
                    let [above, below] = [area.top() + 1.0, area.bottom() - 1.0 - box_size.y].map(|y| Rect::from_min_size(Pos2::new(left, y), box_size));
                    let covered = |r: &Rect| (drawn.worst_tag.is_some_and(|t| t.intersects(*r)), drawn.tips.iter().filter(|q| r.contains(**q)).count());
                    if covered(&below) < covered(&above) { below } else { above }
                }
            };
            crate::widgets::halo_label(&painter, p, tag.min, galley);
            drawn.readout = Some(text);
            drawn.readout_at = Some(tag);
        }
        if background.clicked() {
            probe.choose(None);
        }
        if let Some(k) = preset {
            self.preset(k, motion_ms);
            ui.ctx().request_repaint();
        }
        if let Some(i) = show_on_profile {
            plot.show_place(i, 0.1);
        }
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, crate::i18n::s("tab-trace")));
        drawn.view = self.view;
        self.drawn = drawn;
        show_on_profile.is_some()
    }

    /// The deviation channel: the rounding band, the wash beyond the
    /// limit, the corridor, the zero line, the stems (a band per pixel
    /// column where they crowd), and in its title line a running fit's
    /// largest deviation, the worst stem's tag and the legend.
    #[allow(clippy::too_many_arguments)]
    fn paint_deviation(
        &self,
        painter: &egui::Painter,
        clipped: &egui::Painter,
        p: &Palette,
        (title, area, line): (Rect, Rect, &mut TitleLine),
        m: &Measured,
        facts: &TraceFacts,
        ink: (Option<usize>, bool),
        to_x: impl Fn(f64) -> f32,
        drawn: &mut Drawn,
    ) {
        let fitting = facts.state == State::Fitting;
        // A step of a running fit, or the one a cancelled fit stopped at.
        let step = fitting || facts.state == State::Cancelled;
        let tolerance = facts.corridor.tolerance().filter(|t| t.is_finite() && *t > 0.0);
        let largest = m.deviation.iter().fold(0.0f64, |a, d| a.max(d.abs()));
        // While a fit runs the corridor stays where it is and the stems
        // come and go inside it, also once it is cancelled; else the scale
        // takes the larger of the largest deviation and the corridor.
        let range = match tolerance {
            Some(t) if step => 1.6 * t,
            Some(t) => (1.15 * largest).max(1.6 * t),
            None => 1.15 * largest,
        };
        let range = if range.is_finite() && range > 0.0 { range } else { 1.0 };
        let way = self.way.as_ref().filter(|w| !w.from.deviation[0].is_empty());
        let range = way.map_or(range, |w| egui::lerp(w.from.range..=range, w.at));
        // Where data point `i`'s stem ends.
        let end = |i: usize| way.map_or(m.deviation[i], |w| w.value(&w.from.deviation, m.station[i], m.deviation[i]));
        let zero = area.center().y;
        let half = area.height() / 2.0 - 1.0;
        // The run's own marks end at the channel's edge; a compared run's
        // line leaves the channel where its deviation leaves the scale.
        let unbounded = |d: f64| zero - (d / range) as f32 * half;
        let to_y = |d: f64| unbounded(d.clamp(-range, range));
        let thin = Line::Thin.width();
        let font = FontId::proportional(typeface::MICRO);
        // The data's rounding: a 45° hatch.
        if let Some(r) = facts.rounding.filter(|r| r.is_finite() && *r > 0.0) {
            let band = Rect::from_min_max(Pos2::new(area.left(), to_y(r)), Pos2::new(area.right(), to_y(-r))).intersect(area);
            if band.height() > 0.0 {
                let hatch = painter.with_clip_rect(band);
                let stroke = Stroke::new(thin, p.grid);
                let mut x = band.left() - band.height();
                while x < band.right() {
                    hatch.line_segment([Pos2::new(x, band.bottom()), Pos2::new(x + band.height(), band.top())], stroke);
                    x += size::HATCH;
                }
                drawn.rounding_band = true;
            }
        }
        // The stems in view, in station order, with their x. Alert marks a
        // miss: a step of a running fit needs nothing of the user, nor does
        // the one a fit was cancelled at or an earlier fit of a search, so
        // their stems beyond the corridor stay pencil, with no wash, a
        // step's clipped at the edge.
        let limit = if let Corridor::Max(t) = facts.corridor { Some(t) } else { None };
        let beyond = |d: f64| facts.missed && limit.is_some_and(|t| !keeps_within(d.abs(), t));
        let (lo, hi) = (area.left() - 1.0, area.right() + 1.0);
        let measured = if m.deviation.len() == m.station.len() { m.order.as_slice() } else { &[] };
        drawn.shown.deviation = [measured.iter().map(|&i| m.station[i]).collect(), measured.iter().map(|&i| end(i)).collect()];
        drawn.shown.range = range;
        let stems: Vec<(usize, f32, f64)> = measured
            .iter()
            .map(|&i| (i, to_x(m.station[i]), m.deviation[i]))
            .filter(|(_, x, _)| (lo..=hi).contains(x))
            .collect();
        // The wash where stems cross the limit.
        for (k, (_, x, d)) in stems.iter().enumerate() {
            if !beyond(*d) {
                continue;
            }
            let before = k.checked_sub(1).map_or(*x - size::WASH_REACH, |j| (stems[j].1 + x) / 2.0).max(x - size::WASH_REACH);
            let after = stems.get(k + 1).map_or(*x + size::WASH_REACH, |s| (s.1 + x) / 2.0).min(x + size::WASH_REACH);
            clipped.rect_filled(Rect::from_min_max(Pos2::new(before.min(x - 1.0), area.top()), Pos2::new(after.max(x + 1.0), area.bottom())), 0.0, p.alert_tint);
        }
        // The corridor.
        match facts.corridor {
            Corridor::Max(t) => {
                for y in [to_y(t), to_y(-t)] {
                    Line::Phantom.draw(clipped, &[Pos2::new(area.left(), y + 0.5), Pos2::new(area.right(), y + 0.5)], Stroke::new(thin, p.pencil));
                    drawn.corridor.push(y);
                }
            }
            Corridor::Rms { tolerance: t, rms } => {
                for y in [to_y(t), to_y(-t)] {
                    Line::Dotted.draw(clipped, &[Pos2::new(area.left(), y + 0.5), Pos2::new(area.right(), y + 0.5)], Stroke::new(thin, p.pencil));
                    drawn.corridor.push(y);
                }
                if let Some(r) = rms.filter(|r| r.is_finite() && *r > 0.0) {
                    for y in [to_y(r), to_y(-r)] {
                        clipped.hline(area.x_range(), y + 0.5, Stroke::new(thin, p.pencil));
                        drawn.corridor.push(y);
                    }
                }
            }
            Corridor::None => {}
        }
        // The zero line and the scale's side names.
        painter.hline(area.x_range(), zero.round() + 0.5, Stroke::new(thin, p.rule));
        // In line with the profile's axis above.
        painter.vline(area.left() - 0.5, area.y_range(), Stroke::new(thin, p.rule));
        let gutter = area.left() - size::CONTROL_GAP - 2.0;
        painter.text(Pos2::new(gutter, area.top() + area.height() / 4.0), Align2::RIGHT_CENTER, crate::i18n::s("plots-trace-outside"), font.clone(), p.pencil);
        painter.text(Pos2::new(gutter, area.bottom() - area.height() / 4.0), Align2::RIGHT_CENTER, crate::i18n::s("plots-trace-inside"), font.clone(), p.pencil);
        // The compared runs: a phantom polyline each through their stems'
        // tips (no stems).
        let compared: Vec<(usize, Vec<Pos2>)> = self
            .compared
            .iter()
            .flat_map(|(_, l)| l.iter().enumerate())
            // A mix has none.
            .filter(|(_, l)| !l.deviation.is_empty())
            .map(|(k, l)| (k, l.deviation.iter().map(|(s, d)| Pos2::new(to_x(*s), unbounded(*d))).collect()))
            .collect();
        paint_compared_lines(clipped, p, area, compared, ink, drawn);
        // The stems, or a band per pixel column where they crowd.
        let crowded = |k: usize| {
            let x = stems[k].1;
            k.checked_sub(1).is_some_and(|j| x - stems[j].1 < size::STEM_CROWD) || stems.get(k + 1).is_some_and(|s| s.1 - x < size::STEM_CROWD)
        };
        let mut columns: std::collections::BTreeMap<i32, (f64, f64, bool)> = std::collections::BTreeMap::new();
        for (k, (i, x, d)) in stems.iter().enumerate() {
            if crowded(k) {
                let c = columns.entry(x.floor() as i32).or_insert((0.0, 0.0, false));
                c.0 = c.0.min(end(*i));
                c.1 = c.1.max(end(*i));
                c.2 |= beyond(*d);
                continue;
            }
            let miss = beyond(*d);
            let (color, width, dot) = if miss { (p.alert, Line::Thick.width(), size::MISS_DOT) } else { (p.pencil, thin, size::STEM_DOT) };
            let x = on_pixels(*x, width);
            let tip = Pos2::new(x, to_y(end(*i)));
            clipped.line_segment([Pos2::new(x, zero), tip], Stroke::new(width, color));
            clipped.circle_filled(tip, dot / 2.0, color);
            drawn.tips.push(tip);
            drawn.stems += 1;
            drawn.beyond += usize::from(miss);
        }
        for (x, (low, high, miss)) in &columns {
            let color = if *miss { p.alert } else { p.pencil };
            let band = Rect::from_min_max(Pos2::new(*x as f32, to_y(*high).min(zero)), Pos2::new(*x as f32 + 1.0, to_y(*low).max(zero)));
            clipped.rect_filled(band, 0.0, color);
            drawn.tips.extend([band.center_top(), band.center_bottom()].into_iter().filter(|q| q.y != zero));
            drawn.beyond += usize::from(*miss);
        }
        drawn.bands = columns.len();
        // The legend at the right of the title line: what the lines are,
        // the rounding rightmost.
        #[derive(Clone, Copy, PartialEq)]
        enum Swatch {
            Rounding,
            Phantom,
            Solid,
            Dotted,
        }
        let mut items: Vec<(String, Swatch)> = vec![];
        if let Some(r) = facts.rounding.filter(|r| r.is_finite() && *r > 0.0) {
            items.push((crate::i18n::tf("plots-trace-legend-rounding", &[("rounding", number(r, ".2e").into())]), Swatch::Rounding));
        }
        match facts.corridor {
            Corridor::Max(t) => items.push((crate::i18n::tf("plots-trace-legend-tolerance", &[("tolerance", number(t, ".3g").into())]), Swatch::Phantom)),
            Corridor::Rms { tolerance: t, rms } => {
                if let Some(r) = rms.filter(|r| r.is_finite() && *r > 0.0) {
                    items.push((crate::i18n::tf("plots-trace-legend-rms", &[("deviation", deviation_text(r, Some(t)).into())]), Swatch::Solid));
                }
                items.push((crate::i18n::tf("plots-trace-legend-rms-tolerance", &[("tolerance", tolerance_text(t, rms.unwrap_or_default()).into())]), Swatch::Dotted));
            }
            Corridor::None => {}
        }
        let [sw, sh] = size::SWATCH;
        let width = |text: &str| painter.layout_no_wrap(text.to_string(), font.clone(), p.pencil).size().x + size::CONTROL_GAP + sw;
        // While a fit runs its largest deviation, after the title: at a
        // scale that follows the deviations the stems do not show them fall.
        if fitting && !m.deviation.is_empty() {
            let text = crate::i18n::tf("plots-trace-largest", &[("deviation", number(largest, ".2e").into())]);
            let galley = painter.layout_no_wrap(text.clone(), font.clone(), p.pencil);
            if let Some(left) = line.place(area.left(), galley.size().x) {
                painter.galley(Pos2::new(left, title.center().y - galley.size().y / 2.0), galley, p.pencil);
                drawn.largest = Some(text);
            }
        }
        // The worst stem's tag, on a halo in the title line with a leader
        // to the tip; at the end of a fit, not during. It has its place
        // before the legend (the collision order of the plot kit): over its
        // stem, or as near it as the line has room, the leader slanting down
        // to the tip, so it covers no stem. Only where the line has no room
        // for it at all, beside the stem at the top of the channel.
        let worst = (!fitting && !m.deviation.is_empty())
            .then(|| (0..m.deviation.len()).max_by(|a, b| m.deviation[*a].abs().total_cmp(&m.deviation[*b].abs())))
            .flatten()
            .map(|w| (w, on_pixels(to_x(m.station[w]), if beyond(m.deviation[w]) { Line::Thick.width() } else { thin })))
            .filter(|(_, x)| (area.left() - 0.5..=area.right() + 0.5).contains(x));
        if let Some((w, x)) = worst {
            let d = m.deviation[w];
            let color = if beyond(d) { p.alert } else { p.ink };
            let text = crate::i18n::tf("plots-trace-worst-tag", &[("deviation", deviation_text(d.abs(), limit).into()), ("x", fixed(m.x[w], 3).into())]);
            let galley = painter.layout_no_wrap(text.clone(), font.clone(), color);
            let box_size = EVec2::new(crate::widgets::plot_chip_width(&galley), size::TRACE_CHIP_HEIGHT);
            let in_line = line.place(x - box_size.x / 2.0, box_size.x);
            let corner = match in_line {
                Some(left) => Pos2::new(left, title.center().y - box_size.y / 2.0),
                None => {
                    let gap = size::CONTROL_GAP;
                    let left = if x + gap + box_size.x <= area.right() { x + gap } else { x - gap - box_size.x };
                    Pos2::new(left, area.top() + 1.0)
                }
            };
            let tag = Rect::from_min_size(corner, box_size);
            let tip = Pos2::new(x, to_y(end(w)));
            let inset = size::CONTROL_RADIUS as f32;
            let from = if in_line.is_some() {
                Pos2::new(x.clamp(tag.left() + inset, tag.right() - inset), tag.bottom())
            } else {
                Pos2::new(if tag.left() > x { tag.left() } else { tag.right() }, tag.center().y)
            };
            // The leader in the edge grey, apart from the pencil stems.
            if !tag.contains(tip) {
                painter.line_segment([from, tip], Stroke::new(thin, p.edge));
            }
            crate::widgets::plot_chip(painter, p, tag, galley, false);
            drawn.worst = Some(text);
            drawn.worst_tag = Some(tag);
            drawn.worst_stem = Some(x);
        }
        // The legend, as far right as the line has room, so directly left of
        // a tag that has the right end; its entries go one by one, the
        // data's rounding first, only where it fits nowhere.
        let mut right = area.right();
        while !items.is_empty() {
            let whole = items.iter().map(|(t, _)| width(t) + size::LABEL_GAP).sum::<f32>() - size::LABEL_GAP;
            if let Some(left) = line.place(area.right(), whole) {
                right = left + whole;
                break;
            }
            drawn.legend_dropped.push(items.remove(0).0);
        }
        for (text, swatch) in &items {
            let galley = painter.layout_no_wrap(text.clone(), font.clone(), p.pencil);
            let at = Pos2::new(right - galley.size().x, title.center().y - galley.size().y / 2.0);
            painter.galley(at, galley, p.pencil);
            let s = Rect::from_min_size(Pos2::new(at.x - size::CONTROL_GAP - sw, title.center().y - sh / 2.0), EVec2::new(sw, sh));
            let line = [Pos2::new(s.left(), s.center().y), Pos2::new(s.right(), s.center().y)];
            match swatch {
                Swatch::Rounding => {
                    let b = Rect::from_center_size(s.center(), EVec2::splat(8.0));
                    painter.rect_stroke(b, 0.0, Stroke::new(thin, p.rule), egui::StrokeKind::Inside);
                    let h = painter.with_clip_rect(b);
                    let mut x = b.left() - b.height();
                    while x < b.right() {
                        h.line_segment([Pos2::new(x, b.bottom()), Pos2::new(x + b.height(), b.top())], Stroke::new(thin, p.rule));
                        x += size::HATCH;
                    }
                }
                Swatch::Phantom => {
                    Line::Phantom.draw(painter, &line, Stroke::new(thin, p.pencil));
                }
                Swatch::Solid => {
                    painter.hline(s.x_range(), s.center().y, Stroke::new(thin, p.pencil));
                }
                Swatch::Dotted => {
                    Line::Dotted.draw(painter, &line, Stroke::new(thin, p.pencil));
                }
            }
            right = s.left() - size::LABEL_GAP;
            drawn.legend.push(text.clone());
        }
    }

    /// The axis row: the rule, the ticks and their labels (thinned by the
    /// 14-point rule), the side names (presets) and, while zoomed, "Whole
    /// outline". The preset clicked.
    #[allow(clippy::too_many_arguments)]
    fn paint_axis(
        &self,
        ui: &mut Ui,
        painter: &egui::Painter,
        p: &Palette,
        axis: Rect,
        (x0, x1): (f32, f32),
        to_x: impl Fn(f64) -> f32,
        drawn: &mut Drawn,
    ) -> Option<usize> {
        let m = self.measured.as_ref()?;
        let thin = Stroke::new(Line::Thin.width(), p.rule);
        // From the channels' axis on: the gutter holds the curvature scale's
        // lowest number, which stands across this line.
        painter.hline(x0 - 1.0..=axis.right(), axis.top() + 0.5, thin);
        let font = FontId::proportional(typeface::MICRO);
        let label_y = axis.top() + size::AXIS_TICK + 1.0;
        let x_title = if m.axis.leading.is_some() { crate::i18n::s("plots-axis-xc") } else { crate::i18n::s("plots-axis-x") };
        painter.text(Pos2::new(x0 - size::CONTROL_GAP - 2.0, label_y), Align2::RIGHT_TOP, x_title, font.clone(), p.pencil);
        // The ticks in view.
        let mut ticks: Vec<(f32, String, usize)> =
            m.axis.ticks.iter().map(|(s, l, r)| (to_x(*s), l.clone(), *r)).filter(|(x, _, _)| (x0 - 0.5..=x1 + 0.5).contains(x)).collect();
        if ticks.len() < LEAST_TICKS && !m.axis.ticks.is_empty() {
            // The ends and the leading edge stay.
            ticks.retain(|t| t.2 <= 1);
            ticks.extend(m.ticks_near(self.view, x1 - x0).into_iter().map(|(s, l, r)| (to_x(s), l, r)));
        }
        for (x, _, _) in &ticks {
            painter.vline(x.round() + 0.5, axis.top()..=axis.top() + size::AXIS_TICK, thin);
        }
        // Their labels by rank, each kept clear of those placed (the ends'
        // stand inside the axis).
        ticks.sort_by(|a, b| (a.2, a.0).partial_cmp(&(b.2, b.0)).unwrap());
        let mut taken = crate::axes::Taken::new(size::TRACE_LABEL_GAP);
        for (x, label, _) in ticks {
            let galley = painter.layout_no_wrap(label.clone(), font.clone(), p.pencil);
            let w = galley.size().x;
            let left = (x - w / 2.0).clamp(x0, (x1 - w).max(x0));
            if taken.place(left, left + w) {
                painter.galley(Pos2::new(left, label_y), galley, p.pencil);
                drawn.labels.push((x, label));
            } else {
                drawn.labels_dropped.push((left, left + w));
            }
        }
        drawn.labels.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The axis's tooltip, over its label line.
        let tip = ui.interact(Rect::from_min_max(Pos2::new(x0, axis.top()), Pos2::new(x1, axis.top() + size::TRACE_AXIS / 2.0)), egui::Id::unique("trace_axis"), Sense::hover());
        tip.on_hover_text(crate::i18n::s("trace-axis-tip"));
        // The side names: each centred at its anchor (a side at x/c 0.5, the
        // nose at the leading edge), as near it as the part of its stretch
        // in view, left of Whole outline, holds the word; none where that
        // part is narrower than the word.
        // On the row's last line, clear of the tick labels.
        let names_y = axis.bottom() - typeface::BASE_LINE / 2.0;
        let base = FontId::proportional(typeface::BASE);
        let mut clicked = None;
        let zoomed = self.zoomed();
        let whole = zoomed.then(|| {
            let w = painter.layout_no_wrap(whole_outline().into(), base.clone(), p.pencil).size().x;
            Rect::from_min_max(Pos2::new(x1 - w, axis.top()), Pos2::new(x1, axis.bottom()))
        });
        let (vlo, vhi) = self.target();
        let centre = (vlo + vhi) / 2.0;
        let side_names = side_names();
        if let (Some(stretches), Some(anchors)) = (m.axis.stretches, m.axis.anchors) {
            for (k, (a, b)) in stretches.iter().enumerate() {
                if b <= a {
                    continue;
                }
                let (l, r) = (to_x(*a).max(x0), to_x(*b).min(x1));
                let room = whole.map_or(r, |wr| r.min(wr.left() - size::LABEL_GAP));
                let w = painter.layout_no_wrap(side_names[k].into(), base.clone(), p.pencil).size().x;
                if r - l < w || room - l < w {
                    continue;
                }
                let hit = Rect::from_min_max(Pos2::new(l, axis.top()), Pos2::new(r, axis.bottom()));
                let anchor = to_x(anchors[k]);
                let at = name_centre(anchor, l, room, w);
                let text = Rect::from_center_size(Pos2::new(at, names_y), EVec2::new(w, typeface::BASE_LINE));
                let ink = zoomed && (*a..=*b).contains(&centre);
                let r = ui.interact(hit, egui::Id::unique(("trace_side", k)), Sense::click());
                painter.text(text.center(), Align2::CENTER_CENTER, side_names[k], base.clone(), if ink || r.hovered() { p.ink } else { p.pencil });
                if r.has_focus() {
                    keys_line(&painter, p, text, hit);
                }
                // A preset, as a tab is: the one in view selected.
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, ink, side_names[k]));
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(k + 1);
                }
                drawn.names.push((text, side_names[k].into(), ink));
                drawn.anchors.push(anchor);
            }
        }
        if let Some(wr) = whole {
            let r = ui.interact(wr, egui::Id::unique("trace_whole"), Sense::click());
            painter.text(Pos2::new(wr.right(), names_y), Align2::RIGHT_CENTER, whole_outline(), base, if r.hovered() { p.ink } else { p.pencil });
            if r.has_focus() {
                let text = Rect::from_center_size(Pos2::new(wr.center().x, names_y), EVec2::new(wr.width(), typeface::BASE_LINE));
                keys_line(&painter, p, text, wr);
            }
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, whole_outline()));
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                clicked = Some(0);
            }
            drawn.whole = Some(wr);
        }
        clicked
    }
}

/// The deviation channel's title's tooltip.
fn deviation_tip() -> &'static str {
    crate::i18n::s("plots-trace-deviation-tip")
}

/// The deviation channel's title: of a cancelled run, its last step's.
fn deviation_title(state: State) -> &'static str {
    if state == State::Cancelled {
        crate::i18n::s("plots-trace-deviation-last-step")
    } else {
        crate::i18n::s("plots-trace-deviation")
    }
}

/// The free stretches of a channel's title line, left to right. What stands
/// in the line takes its place in turn, so nothing covers another: the
/// title, the junctions' chips, a running fit's largest deviation, the
/// worst point's tag, the words at the right end and the probe's readout.
struct TitleLine(Vec<(f32, f32)>);

impl TitleLine {
    /// The line from `left`, the title's end and the gap after it, to `right`.
    fn new(left: f32, right: f32) -> Self {
        TitleLine(vec![(left, right)])
    }

    /// Takes a place `width` wide with its left end as near `wanted` as
    /// there is room, a gap from what stands beside it: that left end; none
    /// where no stretch is wide enough.
    fn place(&mut self, wanted: f32, width: f32) -> Option<f32> {
        let held = self.0.iter().enumerate().filter(|(_, (from, to))| to - from >= width);
        // (Not `clamp`, whose bounds rounding can cross.)
        let places = held.map(|(k, (from, to))| (k, wanted.min(to - width).max(*from)));
        let (k, left) = places.min_by(|a, b| (a.1 - wanted).abs().total_cmp(&(b.1 - wanted).abs()))?;
        let (from, to) = self.0[k];
        self.0.splice(k..=k, [(from, left - size::LABEL_GAP), (left + width + size::LABEL_GAP, to)]);
        Some(left)
    }
}

/// An upright line at `x` through each channel's plot area, whose title
/// lines stay free: where it stands, on the pixel.
fn upright(painter: &egui::Painter, drawn: &Drawn, x: f32, color: egui::Color32) -> f32 {
    let x = on_pixels(x, Line::Thin.width());
    for (_, _, area) in &drawn.channels {
        painter.vline(x, area.y_range(), Stroke::new(Line::Thin.width(), color));
    }
    x
}

/// The junctions' chips in the title line `title`, each over its junction's
/// line or as near it as the line has room.
#[allow(clippy::too_many_arguments)]
fn paint_chips(
    ui: &mut Ui,
    painter: &egui::Painter,
    p: &Palette,
    (title, line): (Rect, &mut TitleLine),
    m: &Measured,
    facts: &TraceFacts,
    to_x: impl Fn(f64) -> f32,
    (lo, hi): (f64, f64),
    drawn: &mut Drawn,
) {
    for (k, (s, crate::plots::JunctionChip { text, tip, caution })) in m.junctions.iter().zip(&facts.junctions).enumerate() {
        if !(lo..=hi).contains(s) {
            continue;
        }
        let galley = painter.layout_no_wrap(text.clone(), FontId::proportional(typeface::MICRO), p.ink);
        let w = crate::widgets::plot_chip_width(&galley);
        let Some(left) = line.place(to_x(*s).round() + 0.5 - w / 2.0, w) else { continue };
        let chip = Rect::from_min_size(Pos2::new(left, title.center().y - size::TRACE_CHIP_HEIGHT / 2.0), EVec2::new(w, size::TRACE_CHIP_HEIGHT));
        // An alert border where a jump contradicts the continuity fitted.
        crate::widgets::plot_chip(painter, p, chip, galley, *caution);
        let r = ui.interact(chip, egui::Id::unique("trace").with(("chip", k)), Sense::hover());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
        r.on_hover_text(tip);
        drawn.junctions.push((chip, text.clone(), *caution));
    }
}

/// A channel's one line, in its middle.
fn message(ui: &Ui, p: &Palette, area: Rect, text: &str, drawn: &mut Drawn) {
    crate::plots::centred_hint(ui, area, area, text, p.pencil, size::CONTROL_GAP);
    drawn.messages.push(text.into());
}

/// How a side's name or Whole outline, words of the axis that take the
/// keys over the whole of their stretch `hit`, shows them: the tick labels
/// stand just over the word and leave no room for a border round it, so a
/// 1-point line in the edge grey under it (the focus border's foot), under
/// its descenders and inside the control, covering nothing.
fn keys_line(painter: &egui::Painter, p: &Palette, text: Rect, hit: Rect) {
    let y = text.bottom().min(hit.bottom() - Line::Thin.width()).round() + 0.5;
    painter.hline((text.left() - size::CONTROL_GAP)..=(text.right() + size::CONTROL_GAP), y, Stroke::new(Line::Thin.width(), p.edge));
}

/// The curvature channel's title as a dropdown: the title (drawn at
/// `text` in the title line `title`) with a chevron after it opens a menu
/// of the quantities, the one shown checked. The one chosen.
fn quantity_menu(ui: &mut Ui, p: &Palette, id: egui::Id, title: Rect, text: Rect, quantity: Quantity) -> Option<Quantity> {
    let chevron = Rect::from_center_size(Pos2::new(text.right() + size::GLYPH / 2.0, title.center().y), EVec2::splat(size::GLYPH));
    // A little room either side of the words, so the focus border on the
    // control's edge stays clear of them.
    let hit = Rect::from_min_max(Pos2::new(text.left() - size::CONTROL_GAP, title.top()), Pos2::new(chevron.right() + size::CONTROL_GAP, title.bottom()));
    let response = ui.interact(hit, id.with("quantity"), Sense::click());
    if response.has_focus() {
        ui.painter().add(crate::widgets::focus_border(p, hit, crate::widgets::control_radius(), p.sheet));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, quantity.name()));
    let response = response.on_hover_text(crate::i18n::s("trace-quantity-tip")).on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::widgets::alt_down_opens(ui, &response);
    let chosen = menu::popup(egui::Popup::menu(&response), p, || Menu::choice(Quantity::ALL.map(Quantity::name), Some(quantity.order())));
    // The chevron once the menu is placed: egui's menu place, below, above
    // where there is no room.
    let place = crate::widgets::MenuPlace::below(crate::widgets::MenuPlace::menu_rows(Quantity::ALL.len()));
    crate::widgets::drop_down_glyph(&response, place).paint(ui.painter(), chevron.center(), size::GLYPH, if response.hovered() { p.ink } else { p.pencil });
    chosen.map(|k| Quantity::ALL[k])
}

/// The compared runs' lines (each with its run's place among them) in a
/// channel, under the shown run's: phantom, in pencil, a mix's `sources` in
/// the rule's grey; the one `lit` in ink over the others, which may run
/// along it.
fn paint_compared_lines(clipped: &egui::Painter, p: &Palette, area: Rect, mut lines: Vec<(usize, Vec<Pos2>)>, (lit, sources): (Option<usize>, bool), drawn: &mut Drawn) {
    lines.sort_by_key(|(k, _)| lit == Some(*k));
    for (k, points) in lines {
        let color = if lit == Some(k) { p.ink } else if sources { p.rule } else { p.pencil };
        Line::Phantom.draw(clipped, &points, Stroke::new(size::COMPARED_LINE, color));
        drawn.compared.push((k, area, points));
    }
}

/// The curvature channel: the zero line, the scale, the line in the
/// sections' colours (long-dashed while provisional), the data's own
/// curvature and the curvature points.
#[allow(clippy::too_many_arguments)]
fn paint_curvature(
    painter: &egui::Painter,
    clipped: &egui::Painter,
    p: &Palette,
    area: Rect,
    m: &Measured,
    (line, (compared, ink)): (&[(usize, Vec<(f64, f64)>)], (&[&[(f64, f64)]], (Option<usize>, bool))),
    dots: bool,
    provisional: bool,
    (lo, hi): (f64, f64),
    to_x: impl Fn(f64) -> f32,
    way: Option<&Way>,
    drawn: &mut Drawn,
) {
    let law = |v: f64| (v / m.reference).asinh();
    let in_view = |s: f64| (lo..=hi).contains(&s);
    let data: Vec<(f64, f64)> =
        if dots { m.data_kappa.iter().map(|(i, k)| (m.station[*i], *k)).filter(|(s, _)| in_view(*s)).collect() } else { vec![] };
    // The range fits what is in view, zero included.
    let values = line.iter().flat_map(|(_, l)| l.iter().map(|(_, v)| law(*v))).chain(data.iter().map(|(_, v)| law(*v)));
    // The compared runs' lines count too, in view.
    let values = values.chain(compared.iter().flat_map(|l| l.iter().filter(|(s, _)| in_view(*s)).map(|(_, v)| law(*v))));
    let (mut low, mut high) = values.fold((0.0f64, 0.0f64), |(l, h), v| (l.min(v), h.max(v)));
    if high - low <= 0.0 {
        (low, high) = (-1.0, 1.0);
    }
    let pad = 0.06 * (high - low);
    let scale = [low - if low < 0.0 { pad } else { 0.0 }, high + if high > 0.0 { pad } else { 0.0 }, m.reference];
    let way = way.filter(|w| !w.from.curvature[0].is_empty());
    let scale = way.map_or(scale, |w| std::array::from_fn(|k| egui::lerp(w.from.scale[k]..=scale[k], w.at)));
    drawn.shown.scale = scale;
    let [low, high, reference] = scale;
    // The value `v` of this curve at a station, on the scale.
    let of_curve = |s: f64, v: f64| way.map_or(law(v), |w| w.value(&w.from.curvature, s, law(v)));
    let law = |v: f64| (v / reference).asinh();
    let to_y = |v: f64| area.bottom() - 1.0 - ((v - low) / (high - low)) as f32 * (area.height() - 2.0);
    let thin = Line::Thin.width();
    let font = FontId::proportional(typeface::MICRO);
    // The zero line and the scale: ticks at 0, ±1, ±10, ±100 and ±1000 of
    // the quantity, and where the range holds fewer than three of them at
    // its round values too, the largest first; each label kept clear of
    // those placed.
    let zero = to_y(0.0).round() + 0.5;
    // (Not on the row beside the axis's rule under the channel, where the
    // two would read as one thick line.)
    if zero < area.bottom() - 1.0 {
        painter.hline(area.x_range(), zero, Stroke::new(thin, p.rule));
    }
    // In line with the profile's axis above.
    painter.vline(area.left() - 0.5, area.y_range(), Stroke::new(thin, p.rule));
    let mut taken = crate::axes::Taken::new(size::TRACE_LABEL_GAP);
    let listed = std::iter::once(0.0).chain(CURVATURE_TICKS.iter().flat_map(|v| [*v, -*v]));
    let mut ticks: Vec<f64> = listed.filter(|v| (low..=high).contains(&law(*v))).collect();
    if ticks.len() < LEAST_TICKS {
        let mut round = round_values(reference * low.sinh(), reference * high.sinh(), area.height());
        round.sort_by(|a, b| b.abs().total_cmp(&a.abs()));
        ticks.extend(round);
    }
    for v in ticks {
        let y = to_y(law(v));
        if !taken.place(y, y) {
            continue;
        }
        let y = y.round() + 0.5;
        painter.hline(area.left() - size::AXIS_TICK..=area.left(), y, Stroke::new(thin, p.rule));
        let text = number(v, "g");
        painter.text(Pos2::new(area.left() - size::CONTROL_GAP - 2.0, y), Align2::RIGHT_CENTER, &text, font.clone(), p.pencil);
        drawn.scale.push((y, text));
    }
    // The compared runs' lines under the shown one.
    let lines = compared.iter().map(|l| l.iter().map(|(s, v)| Pos2::new(to_x(*s), to_y(law(*v)))).collect()).enumerate().collect();
    paint_compared_lines(clipped, p, area, lines, ink, drawn);
    // The line.
    for (k, l) in line {
        // Its ends looked up inside the section: at a junction the line
        // before may jump.
        let middle = l.first().zip(l.last()).map_or(0.0, |(a, b)| (a.0 + b.0) / 2.0);
        let values: Vec<f64> = l.iter().map(|(s, v)| of_curve(s + 1e-9 * (middle - s), *v)).collect();
        let points: Vec<Pos2> = l.iter().zip(&values).map(|((s, _), v)| Pos2::new(to_x(*s), to_y(*v))).collect();
        drawn.shown.curvature[0].extend(l.iter().map(|(s, _)| s));
        drawn.shown.curvature[1].extend(values);
        let stroke = Stroke::new(Line::Medium.width(), p.section(*k));
        if provisional {
            Line::LongDashed.draw(clipped, &points, Stroke::new(Line::Medium.width(), stroke.color));
        } else {
            clipped.add(egui::Shape::line(points.clone(), stroke));
        }
        drawn.curvature_points += points.len();
        drawn.curve.push(points);
    }
    drawn.dashed = provisional && !line.is_empty();
    // The data's own curvature.
    for (s, v) in &data {
        clipped.circle_filled(Pos2::new(to_x(*s), to_y(of_curve(*s, *v))), size::DATA_CURVATURE_DOT / 2.0, p.edge);
        drawn.data_dots += 1;
    }
    // The curvature points: extrema as dots, inflections as rings on zero.
    for (k, s, v) in m.extrema.iter().filter(|e| in_view(e.1)) {
        clipped.circle_filled(Pos2::new(to_x(*s), to_y(of_curve(*s, *v))), size::EXTREMUM_DOT / 2.0, p.section(*k));
        drawn.extrema += 1;
    }
    for (k, s) in m.inflections.iter().filter(|e| in_view(e.1)) {
        let r = size::INFLECTION_RING / 2.0 - Line::Medium.width() / 2.0;
        clipped.circle(Pos2::new(to_x(*s), zero), r, p.sheet, Stroke::new(Line::Medium.width(), p.section(*k)));
        drawn.inflections += 1;
    }
}

/// Where a side name `w` wide is centred: on its anchor's x, as near it
/// as the room from `l` to `room` holds the word. Not `clamp`, which
/// panics where rounding leaves its bounds a hair crossed (the room just
/// the word's width): then at the left.
fn name_centre(anchor: f32, l: f32, room: f32, w: f32) -> f32 {
    anchor.min(room - w / 2.0).max(l + w / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_channels_follow_the_sheet() {
        let both = [Channel::Deviation, Channel::Curvature];
        assert_eq!(channels(471.0, &both, Channel::Deviation), vec![(Channel::Deviation, 64.0), (Channel::Curvature, 64.0)]);
        assert_eq!(height(&channels(471.0, &both, Channel::Deviation)), 158.0);
        assert_eq!(height(&channels(377.0, &both, Channel::Deviation)), 134.0);
        assert_eq!(height(&channels(342.0, &both, Channel::Deviation)), 126.0);
        assert_eq!(channels(300.0, &both, Channel::Curvature), vec![(Channel::Curvature, 48.0)]);
        assert_eq!(channels(300.0, &[Channel::Deviation], Channel::Curvature), vec![(Channel::Deviation, 48.0)]);
        assert!(channels(253.0, &both, Channel::Deviation).is_empty());
        assert!(channels(900.0, &[], Channel::Deviation).is_empty());
        // A dragged height, within what the sheet allows: at least 48, at
        // most what leaves the sheet its 140 beside the axis row.
        assert_eq!(channel_range(471.0, 2), (48.0, 150.0));
        assert_eq!(channel_range(300.0, 1), (48.0, 130.0));
        assert_eq!(channel_range(200.0, 2), (48.0, 48.0));
        assert_eq!(dragged(471.0, channels(471.0, &both, Channel::Deviation), None), channels(471.0, &both, Channel::Deviation));
        assert_eq!(dragged(471.0, channels(471.0, &both, Channel::Deviation), Some(94.0)), vec![(Channel::Deviation, 94.0), (Channel::Curvature, 94.0)]);
        assert_eq!(dragged(471.0, channels(471.0, &both, Channel::Deviation), Some(400.0)), vec![(Channel::Deviation, 150.0), (Channel::Curvature, 150.0)]);
        assert_eq!(dragged(300.0, channels(300.0, &both, Channel::Curvature), Some(10.0)), vec![(Channel::Curvature, 48.0)]);
        assert!(dragged(253.0, channels(253.0, &both, Channel::Deviation), Some(94.0)).is_empty());
    }

    /// The axis's 0 is where a symmetric outline whose nose is between two
    /// points is cut, in the middle of the stations of a symmetric fit,
    /// though that place bulges out past the line between the two (review
    /// finding 456).
    #[test]
    fn a_nose_between_two_points_is_in_the_middle_of_the_axis() {
        let mut data = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("0012", true).unwrap().points(15);
        data.remove(14);
        let upper: Vec<Vec2> = [(1.0, 0.0), (0.6, 0.06), (0.1, 0.07), (0.0, 0.04), (0.0, 0.0)].iter().map(|&(x, y)| Vec2::new(x, y)).collect();
        let lower: Vec<Vec2> = upper.iter().rev().map(|q| Vec2::new(q.x, -q.y)).collect();
        let mut plot = MainPlot::default();
        plot.set_data(&data);
        plot.show_curves(vec![BSpline::uniform(4, upper).unwrap(), BSpline::uniform(4, lower).unwrap()], false);
        let (m, _) = Measured::of(&mut plot, (0, Quantity::Curvature, false, true), None, false, 0.0);
        let nose = m.axis.leading.expect("two sides");
        assert!((nose - 0.5).abs() < 1e-6, "{nose}");
    }

    #[test]
    fn a_name_stands_at_its_anchor_as_near_as_its_room_holds() {
        assert_eq!(name_centre(500.0, 400.0, 700.0, 60.0), 500.0);
        assert_eq!(name_centre(900.0, 400.0, 700.0, 60.0), 670.0);
        assert_eq!(name_centre(100.0, 400.0, 700.0, 60.0), 430.0);
        // Room just the word's width, its bounds crossed by rounding
        // (l + w/2 > room - w/2 although room - l >= w): no panic.
        let (l, w, room) = (3.445_241_2_f32, 34.283_86_f32, 37.729_1_f32);
        assert!(room - l >= w && l + w / 2.0 > room - w / 2.0, "the rounding case");
        assert!((name_centre(0.0, l, room, w) - (l + w / 2.0)).abs() < 1e-4);
    }

    /// Where the curvature jumps at a knot (every knot of a quadratic), the
    /// peak before the jump is marked at its own height and the dip behind it
    /// at its, whichever way the curve runs (review finding 293).
    #[test]
    fn an_extremum_at_a_jump_is_marked_at_the_height_of_its_side() {
        let mut legs = vec![Vec2::zeros()];
        for i in 0..4 {
            let (length, angle) = (0.7f64.powi(i), 0.4 * f64::from(i));
            legs.push(legs[i as usize] + length * Vec2::new(angle.cos(), angle.sin()));
        }
        let back: Vec<Vec2> = legs.iter().rev().copied().collect();
        for (points, peak, dip) in [(legs, 0, 1), (back, 1, 0)] {
            let curve = BSpline::uniform(2, points).unwrap();
            let m = Measured::shape_of_curves(vec![curve.clone()], &[], None, (0, Quantity::Curvature, true, true), vec![]);
            let pair = m.extrema.windows(2).find(|w| w[0].1 == w[1].1).expect("a peak and a dip at one knot");
            let u = m.stations.as_ref().unwrap().parameter_in(0, pair[0].1);
            let limits = [comb_values(&curve, &[u - 1e-9], Quantity::Curvature)[0] * m.unit, comb_values(&curve, &[u + 1e-9], Quantity::Curvature)[0] * m.unit];
            assert!(limits[peak].abs() > 1.2 * limits[dip].abs(), "{limits:?}");
            for (extremum, limit) in pair.iter().zip(limits) {
                assert!((extremum.2 - limit).abs() < 1e-6 * limit.abs(), "{pair:?} {limits:?}");
            }
        }
    }

    /// An outline from the upper trailing edge round the nose to the lower
    /// one: ticks where it passes each x/c, the nose at the leading edge,
    /// and the three stretches meeting where x/c is 0.05.
    #[test]
    fn the_axis_names_the_sides_of_an_airfoil() {
        let n = 201;
        let samples: Vec<(f64, Vec2)> = (0..n)
            .map(|i| {
                let t = i as f64 / (n - 1) as f64;
                let a = std::f64::consts::PI * 2.0 * t;
                // x from 1 down to 0 and back, y above then below.
                (t, Vec2::new(0.5 + 0.5 * a.cos(), 0.1 * a.sin()))
            })
            .collect();
        let axis = axis_of(&samples, (0.5, Vec2::new(0.0, 0.0)));
        let le = axis.leading.expect("two-sided");
        assert!((le - 0.5).abs() < 1e-9, "{le}");
        let [upper, nose, lower] = axis.stretches.unwrap();
        assert_eq!((upper.0, lower.1), (0.0, 1.0));
        assert!(nose.0 < le && le < nose.1 && (upper.1, lower.0) == nose);
        let fours: Vec<f64> = axis.ticks.iter().filter(|t| t.1 == "0.4").map(|t| t.0).collect();
        assert_eq!(fours.len(), 2);
        assert!(fours[0] < le && fours[1] > le);
        assert_eq!(axis.ticks.iter().filter(|t| t.1 == "1").count(), 2, "the ends");
        assert_eq!((axis.side_at(0.2), axis.side_at(le), axis.side_at(0.8)), (", upper side", ", nose", ", lower side"));
        // The names' anchors: each side where it passes x/c 0.5, the nose
        // at the leading edge.
        let anchors = axis.anchors.unwrap();
        assert!((anchors[0] - 0.25).abs() < 1e-4 && anchors[1] == le && (anchors[2] - 0.75).abs() < 1e-4, "{anchors:?}");
        // Listed clockwise, from the trailing edge along the lower side:
        // the stations run along the lower side first, and each name
        // stands over its own side.
        let back: Vec<(f64, Vec2)> = samples.iter().map(|s| s.0).zip(samples.iter().rev().map(|s| s.1)).collect();
        let axis = axis_of(&back, (0.5, Vec2::new(0.0, 0.0)));
        let [upper_back, nose_back, lower_back] = axis.stretches.unwrap();
        assert_eq!((lower_back.0, upper_back.1), (0.0, 1.0));
        assert!((lower_back.1, upper_back.0) == nose_back && nose_back.0 < 0.5 && 0.5 < nose_back.1, "{nose_back:?}");
        assert!((nose_back.1 - nose.1).abs() < 1e-9 && (nose_back.0 - nose.0).abs() < 1e-9, "{nose_back:?} {nose:?}");
        assert_eq!((axis.side_at(0.2), axis.side_at(0.8)), (", lower side", ", upper side"));
        let back_anchors = axis.anchors.unwrap();
        assert!((back_anchors[0] - 0.75).abs() < 1e-4 && back_anchors[1] == 0.5 && (back_anchors[2] - 0.25).abs() < 1e-4, "{back_anchors:?}");
        // Sides that never reach x/c 0.5 (a wedge to x/c 0.45 on a chord
        // to (1, 0)): each name at the middle of its stretch.
        let short: Vec<(f64, Vec2)> = (0..n)
            .map(|i| {
                let t = i as f64 / (n - 1) as f64;
                let d = (2.0 * t - 1.0).abs();
                (t, Vec2::new(0.45 * d, if t < 0.5 { 0.3 * d } else { -0.3 * d }))
            })
            .collect();
        let axis = axis_on(&short, 0.5, Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0));
        let ([upper, _, lower], anchors) = (axis.stretches.unwrap(), axis.anchors.unwrap());
        assert_eq!(anchors, [(upper.0 + upper.1) / 2.0, axis.leading.unwrap(), (lower.0 + lower.1) / 2.0]);
    }

    /// On a cambered section at unit chord, whose point farthest from the
    /// trailing edge lies off (0, 0) (0.014 above it on a NACA 4424), the
    /// nose is at x/c 0 exactly, where the axis puts its "0": the places
    /// are along the true chord, not x.
    #[test]
    fn the_nose_is_at_x_over_c_0_on_a_cambered_section() {
        let data = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("4424", true).unwrap().points(61);
        let Ok(Place::Point(i)) = spline_airfoil_designer::geometry::leading_edge(&data) else { panic!("a nose point") };
        assert!(data[i].norm() > 5e-3, "{:?}", data[i]);
        let mut plot = MainPlot::default();
        plot.set_data(&data);
        let (m, _) = Measured::of(&mut plot, (1, Quantity::Curvature, false, false), None, false, 0.0);
        assert_eq!(m.x[i], 0.0);
        assert_eq!(m.axis.leading, Some(m.station[i]));
        let trailing = ChordFrame::of(&data).along((data[0] + data[data.len() - 1]) / 2.0);
        assert!((trailing - 1.0).abs() < 1e-15, "{trailing}");
    }

    /// The nose of a symmetric outline without a nose point is halfway
    /// between the two points beside it, with a curve as before one, and
    /// whichever end the points are listed from: the axis has its "0" there.
    #[test]
    fn a_nose_between_two_points_is_halfway_in_both_listings() {
        let mut points = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("0012", true).unwrap().points(41);
        points.remove(40);
        // A symmetric curve of two sections that meet on the axis.
        let side = |s: f64| [(0.0, 0.0), (0.0, 0.03), (0.1, 0.07), (0.45, 0.07), (0.75, 0.03), (1.0, 0.0)].map(|(x, y)| Vec2::new(x, s * y)).to_vec();
        let curve = |points: Vec<Vec2>| BSpline::uniform(5, points).unwrap();
        for s in [1.0, -1.0] {
            let mut plot = MainPlot::default();
            plot.set_data(&points);
            for fitted in [false, true] {
                if fitted {
                    plot.show_curves(vec![curve(side(s).into_iter().rev().collect()), curve(side(-s))], false);
                }
                let (m, _) = Measured::of(&mut plot, (1, Quantity::Curvature, false, false), None, false, 0.0);
                assert_eq!(m.data_only, !fitted);
                let (a, b, le) = (m.station[39], m.station[40], m.axis.leading.unwrap());
                assert!(((le - a) / (b - a) - 0.5).abs() < 1e-6, "side {s}, fitted {fitted}: {le} between {a} and {b}");
            }
            points.reverse();
        }
    }

    /// A curve that is not a two-sided outline keeps its ticks and drops
    /// the side names.
    #[test]
    fn an_open_curve_has_no_sides() {
        let samples: Vec<(f64, Vec2)> = (0..50).map(|i| (i as f64 / 49.0, Vec2::new(i as f64 / 49.0, 0.0))).collect();
        let axis = axis_of(&samples, (0.0, samples[0].1));
        assert!(axis.leading.is_none() && axis.stretches.is_none());
        assert!(!axis.ticks.is_empty());
    }

    /// The trace shows the comb's quantity: at each tooth its value is the
    /// tooth's, sign included, whichever end the points are listed from
    /// (dκ/ds and d³κ/ds³ take the chain's orientation in both).
    #[test]
    fn the_trace_shows_the_combs_value_either_way_round() {
        use crate::overlays::{comb_parameters, comb_teeth};
        let curve = |points: &[(f64, f64)]| BSpline::uniform(5, points.iter().map(|&(x, y)| Vec2::new(x, y)).collect()).unwrap();
        // The cambered two-section airfoil of the comb's reversal test.
        let chain = vec![
            curve(&[(1.0, 0.0), (0.7, 0.08), (0.4, 0.14), (0.1, 0.12), (0.0, 0.05), (0.0, 0.0)]),
            curve(&[(0.0, 0.0), (0.0, -0.03), (0.15, -0.05), (0.45, -0.02), (0.75, 0.0), (1.0, 0.0)]),
        ];
        let back: Vec<BSpline> = chain.iter().rev().map(BSpline::reversed).collect();
        for curves in [chain, back] {
            for quantity in Quantity::ALL {
                let teeth = comb_teeth(&curves, quantity, 40);
                let m = Measured::shape_of_curves(curves.clone(), &[], None, (0, quantity, false, true), vec![]);
                let stations = m.stations.as_ref().unwrap();
                let mut compared = 0;
                for (k, section) in teeth.sections.iter().enumerate() {
                    for (u, tooth) in comb_parameters(&curves[k], 40).into_iter().zip(section) {
                        // Away from the ends, where a station may name the
                        // neighbouring section.
                        if !(0.05..=0.95).contains(&u) || tooth.value.abs() < 1e-3 * teeth.reference {
                            continue;
                        }
                        let v = m.value_at(stations.station(k, u), quantity).unwrap();
                        assert!(
                            (v - tooth.value).abs() <= 1e-3 * tooth.value.abs().max(teeth.reference),
                            "quantity {quantity:?}, section {k}, u {u}: trace {v}, comb {}",
                            tooth.value
                        );
                        compared += 1;
                    }
                }
                assert!(compared > 40, "{quantity:?}: {compared}");
            }
        }
    }

    /// The same airfoil listed from either end shows the same curvature in
    /// the trace, sign included, at the same place of the outline: the
    /// line of each quantity, the curvature points and the data's own
    /// curvature, κ positive where the outline is convex. Listed the other
    /// way the trace runs the other way: the place at station s is at 1 - s.
    #[test]
    fn the_trace_shows_the_same_curvature_either_way_round() {
        use spline_airfoil_designer::bspline_varpro::basis::linspace;
        let curve = |points: &[(f64, f64)]| BSpline::uniform(5, points.iter().map(|&(x, y)| Vec2::new(x, y)).collect()).unwrap();
        // The cambered two-section airfoil of the comb's reversal test.
        let chain = vec![
            curve(&[(1.0, 0.0), (0.7, 0.08), (0.4, 0.14), (0.1, 0.12), (0.0, 0.05), (0.0, 0.0)]),
            curve(&[(0.0, 0.0), (0.0, -0.03), (0.15, -0.05), (0.45, -0.02), (0.75, 0.0), (1.0, 0.0)]),
        ];
        let back: Vec<BSpline> = chain.iter().rev().map(BSpline::reversed).collect();
        // Data on the curves, the junction once.
        let data: Vec<Vec2> =
            chain.iter().enumerate().flat_map(|(k, c)| linspace(0.0, 1.0, 30).into_iter().skip(usize::from(k > 0)).map(|u| c.point(u))).collect();
        let data_back: Vec<Vec2> = data.iter().rev().copied().collect();
        let n = data.len();
        for quantity in Quantity::ALL {
            let key = (0, quantity, true, true);
            let f = Measured::shape_of_curves(chain.clone(), &data, None, key, vec![]);
            let b = Measured::shape_of_curves(back.clone(), &data_back, None, key, vec![]);
            let junction = f.junctions[0];
            assert!((junction - (1.0 - b.junctions[0])).abs() < 1e-9);
            let mut compared = 0;
            for s in linspace(0.01, 0.99, 99).into_iter().filter(|s| (s - junction).abs() > 0.01) {
                let (vf, vb) = (f.value_at(s, quantity).unwrap(), b.value_at(1.0 - s, quantity).unwrap());
                assert!((vf - vb).abs() <= 1e-3 * vf.abs().max(f.reference), "quantity {quantity:?} at {s}: {vf} against {vb}");
                compared += usize::from(vf.abs() > 1e-3 * f.reference);
            }
            assert!(compared > 80, "{quantity:?}: {compared}");
            if quantity != Quantity::Curvature {
                assert!(f.extrema.is_empty(), "the curvature points are of κ");
                continue;
            }
            // The curvature points: the same places, the same values.
            assert!(!f.extrema.is_empty() && f.extrema.len() == b.extrema.len(), "{:?} against {:?}", f.extrema, b.extrema);
            let largest = f.extrema.iter().map(|e| e.2.abs()).fold(0.0, f64::max);
            for ((kf, sf, vf), (kb, sb, vb)) in f.extrema.iter().zip(b.extrema.iter().rev()) {
                assert!(*kf == 1 - kb && (sf - (1.0 - sb)).abs() < 1e-6 && (vf - vb).abs() <= 1e-6 * largest, "{sf} {vf} against {sb} {vb}");
            }
            assert_eq!(f.inflections.len(), b.inflections.len());
            for ((kf, sf), (kb, sb)) in f.inflections.iter().zip(b.inflections.iter().rev()) {
                assert!(*kf == 1 - kb && (sf - (1.0 - sb)).abs() < 1e-6, "{sf} against {sb}");
            }
            // The data's own curvature, point by point.
            assert_eq!(f.data_kappa.len(), n - 2);
            for ((i, kf), (j, kb)) in f.data_kappa.iter().zip(b.data_kappa.iter().rev()) {
                assert!(*i == n - 1 - j && (kf - kb).abs() <= 1e-12 * kf.abs(), "{i}: {kf} against {kb}");
            }
            // Convex at the nose: positive, both ways round.
            let nose = f.value_at(junction - 0.02, Quantity::Curvature).unwrap();
            assert!(nose > 0.0 && b.value_at(1.0 - junction + 0.02, Quantity::Curvature).unwrap() > 0.0, "{nose}");
            let data_nose = f.data_kappa.iter().find(|(i, _)| *i == 29).map(|(_, k)| *k).unwrap();
            assert!(data_nose > 0.0, "{data_nose}");
        }
    }

    /// The curvature line and the readout hold the curve's own values at
    /// any width and zoom: on an airfoil of two cubics with interior knots,
    /// where dκ/ds jumps and d²κ/ds² and d³κ/ds³ with it, each quantity at
    /// each place the line is drawn through, 300 and 1200 pixels wide over
    /// the whole outline and over a tenth of it, and the readout there, are
    /// the exact values on a unit chord.
    #[test]
    fn the_curvature_line_is_exact_at_any_width_and_zoom() {
        let cubic = |points: &[(f64, f64)]| BSpline::uniform(3, points.iter().map(|&(x, y)| Vec2::new(x, y)).collect()).unwrap();
        let chain = vec![
            cubic(&[(1.0, 0.0), (0.8, 0.05), (0.6, 0.1), (0.4, 0.13), (0.2, 0.12), (0.05, 0.07), (0.0, 0.03), (0.0, 0.0)]),
            cubic(&[(0.0, 0.0), (0.0, -0.02), (0.05, -0.04), (0.2, -0.05), (0.4, -0.04), (0.6, -0.02), (0.8, -0.01), (1.0, 0.0)]),
        ];
        for quantity in Quantity::ALL {
            let m = Measured::shape_of_curves(chain.clone(), &[], None, (0, quantity, false, true), vec![]);
            let stations = m.stations.as_ref().unwrap();
            for (stretch, width) in [((0.0, 1.0), 300.0), ((0.0, 1.0), 1200.0), ((0.2, 0.3), 300.0), ((0.2, 0.3), 1200.0)] {
                // (station, drawn, exact) of the line, then of the readout.
                let mut places = vec![];
                for (k, line) in m.line(quantity, stretch, width) {
                    for (s, v) in line {
                        places.push((s, v, chain[k].curvature_and_derivatives(stations.parameter_in(k, s))[quantity.order()] * m.unit));
                        let (j, u) = stations.parameter(s).unwrap();
                        places.push((s, m.value_at(s, quantity).unwrap(), chain[j].curvature_and_derivatives(u)[quantity.order()] * m.unit));
                    }
                }
                let largest = places.iter().fold(0.0, |a: f64, p| a.max(p.2.abs()));
                let (s, v, e) = places.into_iter().max_by(|a, b| (a.1 - a.2).abs().total_cmp(&(b.1 - b.2).abs())).unwrap();
                assert!(
                    (v - e).abs() <= 1e-12 * largest,
                    "quantity {quantity:?}, {stretch:?} at {width}: at {s} {v} against {e} (largest {largest})"
                );
            }
        }
    }

    /// The trace glides alike at every zoom: what is left when a glide ends
    /// is a small part of the stretch in view, not of the outline, so deep
    /// in it does not jump at the end, and over the whole outline it does
    /// not go on unseen (review finding 436).
    #[test]
    fn a_glide_ends_alike_at_every_zoom() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        for span in [0.5, 0.01, LEAST_SPAN] {
            let mut trace = Trace { view: (0.2, 0.2 + span), ..Default::default() };
            trace.go((0.2 + span / 2.0, 0.2 + 1.5 * span), 650);
            let (mut frames, mut last) = (0, 0.0);
            while trace.glide.is_some() {
                assert!(frames < 1000);
                time += 1.0 / 60.0;
                let before = trace.view.0;
                let mut output = ctx.run_ui(egui::RawInput { time: Some(time), ..Default::default() }, |ui| trace.step(ui.ctx(), 650));
                output.textures_delta.clear();
                (frames, last) = (frames + 1, trace.view.0 - before);
            }
            assert!((trace.view.0 - (0.2 + span / 2.0)).abs() < 1e-12, "{:?}", trace.view);
            assert!((120..=170).contains(&frames), "{frames} frames over a stretch of {span}");
            assert!(last < 2e-4 * span, "a last step of {last} over a stretch of {span}");
        }
    }

    #[test]
    fn a_view_stays_on_the_outline() {
        let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-12 && (a.1 - b.1).abs() < 1e-12;
        assert!(near(clamp_view((-0.2, 0.3)), (0.0, 0.5)));
        assert!(near(clamp_view((0.9, 1.4)), (0.5, 1.0)));
        let (lo, hi) = clamp_view((0.5, 0.5));
        assert!((hi - lo - LEAST_SPAN).abs() < 1e-12);
    }

    /// The quantities, the side names and the readout's place are said in
    /// the active language.
    #[test]
    fn the_trace_speaks_the_active_language() {
        use crate::i18n::{tf, Locale, ThreadLocale};
        let english = ThreadLocale::new(Locale::En);
        assert_eq!(Quantity::ALL.map(Quantity::name), ["Curvature (κ)", "Gradient (dκ/ds)", "Acceleration (d²κ/ds²)", "Jerk (d³κ/ds³)"]);
        for (side, words) in [("upper", "x 0.300, upper side"), ("lower", "x 0.300, lower side"), ("nose", "x 0.300, nose"), ("none", "x 0.300")] {
            assert_eq!(tf("plots-trace-place", &[("x", "0.300".into()), ("side", side.into())]), words);
        }
        drop(english);
        let _german = ThreadLocale::new(Locale::De);
        assert_eq!(side_names(), ["Oberseite", "Nase", "Unterseite"]);
        assert_eq!(Quantity::Jerk.name(), "Ruck (d³κ/ds³)");
        assert_eq!(tf("plots-trace-place", &[("x", "0.300".into()), ("side", "lower".into())]), "x 0.300, Unterseite");
        assert_eq!(deviation_title(State::Cancelled), "Abweichung des letzten Schritts");
    }
}
