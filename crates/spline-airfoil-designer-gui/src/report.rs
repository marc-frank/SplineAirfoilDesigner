//! The report column: the report of the shown run (its verdict, its groups
//! of facts with the shape chart and the convergence chart) and the Points
//! tab. It stands beside the profile in wide windows; in narrow ones its
//! tabs fold into the sheet's title row (crate::sheet).

use eframe::egui::{self, Align, Layout, Rect, RichText, Sense, Ui};
use spline_airfoil_designer::analysis::{deviation_text, tolerance_text, fit_report_for, precision_floor_in_chords, Jump, Report};
use spline_airfoil_designer::bspline_varpro::airfoil::Shape;
use spline_airfoil_designer::formatting::{fixed, format_duration, grouped, number, tab_row};
use spline_airfoil_designer::geometry::{AirfoilData, Chord, ChordFrame, Place, Side};
use spline_airfoil_designer::models::{junctions_text, Junction, ToleranceMetric};
use spline_airfoil_designer::optimize::SearchEnd;
use spline_airfoil_designer::project::{AlignTo, Run};

use crate::app::App;
use crate::explorer::Row;
use crate::i18n::{count, s, t, tf};
use crate::mixing::{radius_text, share_at_chord};
use crate::plots::{shape_plot, View};
use crate::runs::{fit_attention, run_attention, search_attention, Attention};
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets;

/// The report of the shown fit; `key` tells the fit it belongs to.
pub struct ReportPanel {
    pub key: u64,
    pub report: Report,
    /// The shape for its chart, measured when the chart is first drawn
    /// (`None` until then): the report keeps its maxima alone, and
    /// measuring it is the slow part of a report.
    pub shape: Option<Option<Shape>>,
    pub view: View,
    /// The chord of the fit's curve ([`Chord::of_curves`]), measured once
    /// with the panel: what the offer to align the run to it says.
    pub chord: Option<Chord>,
}

/// The report column's tabs, in English; shown as [`report_tabs`].
pub const REPORT_TABS: [&str; 2] = ["Report", "Points"];

/// [`REPORT_TABS`] in the active language.
pub fn report_tabs() -> [&'static str; 2] {
    [s("tab-report"), s("tab-points")]
}

/// The Points tab's choice: the airfoil's points or the fit's control
/// points, in English; shown as [`point_kinds`].
pub const POINT_KINDS: [&str; 2] = ["Data", "Control points"];

/// [`POINT_KINDS`] in the active language.
#[allow(dead_code)] // For the Points tab's choice (explorer.rs).
pub fn point_kinds() -> [&'static str; 2] {
    [s("tab-data"), s("tab-control-points")]
}

/// What the convergence chart's choices offer, in the active language.
fn loss_x() -> [&'static str; 2] {
    [s("plots-loss-x-evaluations"), s("plots-loss-x-time")]
}

fn loss_log() -> [&'static str; 4] {
    [s("plots-loss-log-none"), s("plots-loss-log-x"), s("plots-loss-log-y"), s("plots-loss-log-both")]
}

/// The groups of the Report tab, in order (Search only in the report of a
/// search's row), and whether each starts open:
/// Deviation and Solver do (the convergence chart is the first thing in
/// Solver, so it shows after every fit with no click).
pub const GROUPS: [(&str, bool); 7] =
    [("Search", false), ("Deviation", true), ("Fairness", false), ("Junctions", false), ("Curve", false), ("Shape", false), ("Solver", true)];

/// A group's name as its head shows it, in the active language (`name`
/// is its key in the store and in [`GROUPS`]).
fn group_label(name: &'static str) -> &'static str {
    match name {
        "Deviation" => s("plots-group-deviation"),
        "Fairness" => s("plots-group-fairness"),
        "Junctions" => s("plots-group-junctions"),
        "Curve" => s("plots-group-curve"),
        "Shape" => s("plots-group-shape"),
        "Solver" => s("plots-group-solver"),
        "Search" => s("plots-group-search"),
        _ => name,
    }
}

/// The verdict of the shown run: a lamp when it needs attention, its short
/// form for the sheet's title row, the shortest where that is too narrow
/// (none without a lamp: it needs nothing of the user, and goes), and the
/// sentence the report heads with.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    pub lamp: Option<Glyph>,
    pub short: String,
    pub shortest: Option<String>,
    pub full: String,
}

/// What a notice's action does: each is a fix known to work.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NoticeAction {
    /// Shows data point `i` (the worst) on the profile, selected.
    ShowPoint(usize),
    /// Sets the tolerance to a value the fit already meets.
    UseTolerance(f64),
    /// Sets Auto tolerance, which the fit already meets.
    UseAutoTolerance,
    /// Fits the cancelled run's settings again: a search's, where the run
    /// was one fit of a search.
    FitAgain(Row),
    /// Aligns the shown run to its own curve's chord
    /// ([`App::align_shown_to_curve`]).
    AlignToCurve,
    /// Shows the shown run as fitted again ([`App::revert_shown`]).
    Revert,
    /// Takes the airfoils left out of the mix off its list: those without a
    /// fit of the group and those gone from the project
    /// ([`crate::mix::Mix::remove_unfitted`]).
    RemoveUnfitted,
    /// Mixes the newer fits of the airfoils whose fits are not joined as a
    /// mix keeps it ([`App::mix_smooth_fits`]).
    MixSmoothFits,
    /// Opens the shown run, a stored mix, in Mixing ([`App::adjust_mix`]).
    AdjustMix(u32),
}

impl NoticeAction {
    /// What its button does, on hover, where its label does not say it
    /// all.
    pub fn tooltip(&self) -> Option<&'static str> {
        match self {
            NoticeAction::AlignToCurve => Some(s("plots-align-to-curve-tip")),
            NoticeAction::Revert => Some(s("report-revert-tip")),
            NoticeAction::RemoveUnfitted => Some(s("mixing-remove-them-tip")),
            NoticeAction::MixSmoothFits => Some(s("mixing-newer-fits-tip")),
            NoticeAction::AdjustMix(_) => Some(s("plots-adjust-mix-tip")),
            _ => None,
        }
    }
}

// The words of the offer to align a run and of an aligned run's report,
// in English as the tests name them; the window shows them in the active
// language (`actions-align-menu-curve`, `plots-align-to-curve-tip`, `plots-shown-aligned`,
// `plots-revert`, `report-revert-tip`).

/// The button of the offer ([`App::align_offer`]).
#[cfg(test)]
pub const ALIGN_TO_CURVE: &str = "Align to curve";

/// Its tooltip.
#[cfg(test)]
pub const ALIGN_TO_CURVE_TIP: &str = "Transform this run, its curve and its data together, so the fitted curve's nose lies at (0,\u{a0}0) and its trailing edge at (1,\u{a0}0). Other runs and the airfoil's points stay as they are.";

/// What the report of a run aligned to its curve says of it, where the
/// offer was.
#[cfg(test)]
pub const SHOWN_ON_CURVE: &str = "Aligned to its curve. The airfoil's points are unchanged; this run shows them transformed with it.";

/// The button under it, which reverts the run, and its tooltip.
#[cfg(test)]
pub const REVERT: &str = "Revert";
#[cfg(test)]
pub const REVERT_TIP: &str = "Revert this run to its original coordinates";

/// A notice of the shown run (design language, Notices and adjustment notes): a
/// problem in Reading text after an alert bar, and its actions as secondary
/// buttons. It belongs to the run and cannot be closed.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    /// What the lines over the notices in the Report tab say as well: said
    /// only where the notice stands without them ([`Self::alone`]).
    pub known: String,
    pub text: String,
    pub actions: Vec<(String, NoticeAction)>,
}

impl Notice {
    /// A notice that says nothing the report's lines over it do.
    pub fn new(text: String, actions: Vec<(String, NoticeAction)>) -> Self {
        Notice { known: String::new(), text, actions }
    }

    /// The notice as it stands without the report, floating over the
    /// profile: with all it has to say.
    pub fn alone(self) -> Self {
        let text = [self.known, self.text].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        Notice::new(text, self.actions)
    }
}

/// The next value of the 1-2-5 series at or above `v`: 8.24e-06 gives
/// 1e-05, 1.2e-06 gives 2e-06. A value without a step (zero, infinite or no
/// number) comes back as it is.
pub fn next_125(v: f64) -> f64 {
    if !(v.is_finite() && v > 0.0) {
        return v;
    }
    let decade = 3 * v.log10().floor() as i32;
    (decade..).map(crate::widgets::ladder).find(|c| *c >= v * (1.0 - 1e-12)).unwrap_or(v)
}

/// Which fit a report panel is of: its control points and its error.
fn fit_key(fit: &spline_airfoil_designer::models::FitResult) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for c in fit.section_control_points.iter().flatten() {
        (c.x.to_bits(), c.y.to_bits()).hash(&mut h);
    }
    fit.final_error.to_bits().hash(&mut h);
    h.finish()
}

/// What tells the messages of a run's curve that it is a mix's, which was
/// not fitted: the argument `$mix`, yes or no.
pub(crate) fn mix_arg(run: Option<&Run>) -> (&'static str, crate::i18n::FluentValue<'static>) {
    ("mix", if run.is_some_and(Run::is_mix) { "yes" } else { "no" }.into())
}

/// The curves the report of `fit`, the shown fit, was measured on, which
/// say what of it is rounding ([`Report::resolved_junctions`]): as fitted,
/// where `run`, the run it is of, shows it moved.
fn measured_curves(fit: &spline_airfoil_designer::models::FitResult, run: Option<&Run>) -> Vec<spline_airfoil_designer::BSpline> {
    run.filter(|r| r.transform.is_some()).map_or(fit, |r| &r.result).curves()
}

/// What the offer to align a run says of its curve, whose chord is off
/// (0, 0) to (1, 0) by more than `within`, in the units of its points:
/// where its nose lies, how far its chord is off level (its trailing edge
/// above or below its nose by more than that) and by how much it is too
/// long or too short, each where it is off by more than that, as one
/// sentence naming the fitted curve first, then the scope; `None` where
/// none is.
pub fn chord_off(chord: &Chord, within: f64) -> Option<String> {
    let (le, te) = (chord.leading, chord.trailing);
    let long = chord.length() - 1.0;
    let angle = ((te.y - le.y).abs() > within).then(|| number(chord_angle(chord), ".3g"));
    let length = (long.abs() > within).then(|| {
        let way = if long > 0.0 { "long" } else { "short" };
        tf("plots-chord-length-off", &[("way", way.into()), ("length", number(long.abs(), ".3g").into())])
    });
    let nose = (le.norm() > within).then(|| number(le.norm(), ".3g"));
    // One whole sentence for each set of what is off (in English the
    // clauses joined with commas and a final "and", the chord's two parts
    // sharing theirs).
    let case = match (nose.is_some(), angle.is_some(), length.is_some()) {
        (false, false, false) => return None,
        (true, false, false) => "nose",
        (false, true, false) => "angle",
        (false, false, true) => "length",
        (false, true, true) => "angle-length",
        (true, true, false) => "nose-angle",
        (true, false, true) => "nose-length",
        (true, true, true) => "all",
    };
    let args = [
        ("case", case.into()),
        ("nose", nose.unwrap_or_default().into()),
        ("angle", angle.unwrap_or_default().into()),
        ("length", length.unwrap_or_default().into()),
    ];
    Some(tf("plots-chord-off", &args))
}

/// How far `chord` is off level, in degrees, whichever way.
fn chord_angle(chord: &Chord) -> f64 {
    let d = chord.trailing - chord.leading;
    d.y.atan2(d.x).to_degrees().abs()
}

/// Where `chord`, the chord of a stored mix's curve, lies, as facts: its
/// nose, its length and its angle (positive with the trailing edge above
/// the nose). A mix has no data its curve could lie off, so this is no
/// notice. What is within the rounding of the map that aligns it reads 0.
fn chord_facts(chord: &Chord) -> [Fact; 3] {
    let rounding = 1e-12 * chord.length().max(1.0);
    let exact = |v: f64| if v.abs() <= rounding { 0.0 } else { v };
    let d = chord.trailing - chord.leading;
    let nose = [("x", number(exact(chord.leading.x), ".3g").into()), ("y", number(exact(chord.leading.y), ".3g").into())];
    [
        fact(t("plots-fact-nose"), tf("plots-nose-at", &nose)),
        fact(t("plots-fact-chord-length"), number(chord.length(), ".6g")),
        fact(t("plots-fact-chord-angle"), number(exact(d.y).atan2(d.x).to_degrees(), ".3g") + "°"),
    ]
}

/// What the message log says of a run aligned to its curve, whose chord was
/// `chord` before.
pub fn aligned_words(run: u32, chord: &Chord) -> String {
    let args = [
        ("run", run.to_string().into()),
        ("nose", number(chord.leading.norm(), ".3g").into()),
        ("angle", number(chord_angle(chord), ".3g").into()),
        ("length", number(chord.length(), ".6g").into()),
    ];
    tf("plots-run-aligned", &args)
}

/// A search's message in plain words, as a sentence: what stopped it.
/// "Tolerance not reached: 11 control points are as many as the points of
/// a section allow; the closest fit, ..." gives "11 control points are as
/// many as the points of a section allow."
///
/// The message is stored in English (a project file keeps it so); what
/// the core writes today is read by its structure ([`SearchEnd::parse`])
/// and said in the active language. The reasons older versions wrote are
/// read from their stored English; one this version does not know is
/// shown as stored.
fn search_reason(message: &str) -> Option<String> {
    match SearchEnd::parse(message) {
        Some(SearchEnd::FitsUsed { fits, .. }) => return Some(tf("plots-search-stopped-after-fits", &[("count", count(fits))])),
        Some(SearchEnd::AtLimit { limit, .. }) => return Some(tf("plots-search-reason-section-limit", &[("count", count(limit))])),
        Some(SearchEnd::Stopped | SearchEnd::Within { .. }) => return None,
        Some(other) => return other.reason(),
        None => {}
    }
    let rest = message.strip_prefix("Tolerance not reached")?.trim_start_matches(':').trim();
    let rest = rest.split("; the closest fit").next().unwrap_or(rest).trim_end_matches('.').trim();
    if rest.is_empty() {
        return None;
    }
    let number_before = |text: &str, tail: &str| text.strip_suffix(tail).and_then(|n| n.parse::<usize>().ok());
    if let Some(fits) = rest.strip_prefix("in ") {
        return Some(match number_before(fits, " fits") {
            Some(n) => tf("plots-search-stopped-after-fits", &[("count", count(n))]),
            None => tf("plots-search-stopped-after", &[("fits", fits.into())]),
        });
    }
    if let Some(n) = number_before(rest, " control points are as many as the points of a section allow") {
        return Some(tf("plots-search-reason-section-limit", &[("count", count(n))]));
    }
    if let Some(limit) = rest.strip_prefix("the next refinement takes more control points than the limit allows (").and_then(|r| r.strip_suffix(')')) {
        return Some(tf("plots-search-reason-limit", &[("limit", limit.into())]));
    }
    if let Some(spacing) = rest.strip_prefix("the worst knot spans are as narrow as the knot spacing ").and_then(|r| r.strip_suffix(" allows")) {
        return SearchEnd::KnotSpacing { spacing: spacing.into() }.reason();
    }
    match rest {
        "no knot span can be refined further" => return SearchEnd::NoRefinement.reason(),
        "within max_iterations" => return SearchEnd::Rounds.reason(),
        _ => {}
    }
    let mut chars = rest.chars();
    let sentence: String = chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default();
    Some(format!("{sentence}."))
}

/// A fact of a group: its label, value, a note under the value, and whether
/// the value needs attention. A head (a junction's) is a line of its own
/// over the facts that follow it, its label across the whole width.
struct Fact {
    label: String,
    value: String,
    note: Option<String>,
    alert: bool,
    tip: &'static str,
    head: bool,
    /// A caution, said on hover: a head begins with the hollow-triangle
    /// lamp in alert; another fact says it over its label and its value,
    /// which needs attention (`alert`).
    caution: Option<String>,
}

/// A junction of the shown fit, as the profile's and the trace's chips
/// and the report's blocks say it ([`App::junction_facts`]).
pub(crate) struct JunctionFact {
    /// Where it is ("at the nose", "at x 0.300, upper side"), or its
    /// number where the airfoil on screen is cut otherwise.
    pub at: String,
    /// The continuity it was fitted with, or a mix has, where the run
    /// says.
    pub fitted: Option<Junction>,
    /// Corners joined it with G0.
    pub corner: bool,
    /// What the report measured there: its row of the junction table.
    pub measured: Option<[String; 5]>,
    /// A jump measured there that the continuity fitted rules out, said:
    /// "Fitted G2, but the curvature jumps by 0.42 here."
    pub caution: Option<String>,
    /// That jump.
    pub jump: Option<Jump>,
}

fn fact(label: impl Into<String>, value: impl Into<String>) -> Fact {
    Fact { label: label.into(), value: value.into(), note: None, alert: false, tip: "", head: false, caution: None }
}

/// Where a place on an airfoil is, as words say it: its x/c and side, or
/// the nose ([`place_of`]).
struct Spot {
    x: String,
    side: Side,
}

impl Spot {
    fn args(&self) -> [(&'static str, crate::i18n::FluentValue<'_>); 2] {
        let side = match self.side {
            Side::Upper => "upper",
            Side::Lower => "lower",
            Side::Nose => "nose",
        };
        [("x", self.x.as_str().into()), ("side", side.into())]
    }

    /// "at x 0.570, lower side", "at the nose".
    fn at(&self) -> String {
        tf("plots-place-at", &self.args())
    }

    /// "near x 0.570, lower side", "near the nose".
    fn near(&self) -> String {
        tf("plots-place-near", &self.args())
    }
}

/// Where a place on an airfoil is (a point, or a junction inserted between
/// two): x/c, along the chord from the leading edge
/// ([`spline_airfoil_designer::geometry::ChordFrame`]), and its side, or
/// the nose, beside the nose as the airfoil is cut
/// ([`AirfoilData::side_of`]), so that a run is described on the cut it
/// was fitted on.
fn spot_of(airfoil: &AirfoilData, at: &Place) -> Spot {
    let x = airfoil.outline.chord_frame().along(at.point(&airfoil.outline.coordinates));
    Spot { x: fixed(x, 3), side: airfoil.side_of(at) }
}

/// [`spot_of`] in words: "at x 0.570, lower side", or "at the nose".
fn place_of(airfoil: &AirfoilData, at: &Place) -> String {
    spot_of(airfoil, at).at()
}

/// Where junction `k` of `airfoil`'s cut is ("at the nose", "at x 0.300,
/// upper side").
pub(crate) fn junction_place(airfoil: &AirfoilData, k: usize) -> Option<String> {
    airfoil.cut.junctions.get(k).map(|at| place_of(airfoil, at))
}

/// Where junction `k` of a chain of `sections` is, whose outline `points`
/// has it at `index`, in the words of [`place_of`]: the middle one of an
/// even number is the nose.
pub(crate) fn place_of_junction(points: &[spline_airfoil_designer::Vec2], sections: usize, k: usize, index: usize) -> String {
    use spline_airfoil_designer::geometry::{side_of, ChordFrame};
    let Some(at) = points.get(index) else { return (k + 1).to_string() };
    let side = if sections == 2 * (k + 1) { Side::Nose } else { side_of(points, index) };
    Spot { x: fixed(ChordFrame::of(points).along(*at), 3), side }.at()
}

/// What a group shows beside its facts.
#[derive(Clone, Copy, PartialEq)]
enum Chart {
    None,
    Shape,
    Convergence,
}

struct Group {
    name: &'static str,
    summary: String,
    facts: Vec<Fact>,
    chart: Chart,
    /// A sentence over the facts.
    lead: Option<String>,
    /// A caution among its facts: closed, its head begins its values with
    /// the hollow-triangle lamp in alert, and says this on hover.
    caution: Option<String>,
}

/// The Report tab's content, gathered before it is drawn.
#[derive(Default)]
struct Content {
    /// With several rows selected, what is selected and what the plots
    /// draw of it ([`App::selection_line`]), over the title.
    selection: Option<String>,
    title: String,
    sub: Vec<String>,
    what: Option<String>,
    /// The run, where it is a stored mix: the report offers Adjust mix
    /// under what it says of it.
    mix: Option<u32>,
    verdict: Option<Verdict>,
    notices: Vec<Notice>,
    /// How the run lies to its curve's chord, where the report says it,
    /// and what the button under it does: a run that is aligned (Revert),
    /// or one offered to be (Align to curve). No problem, so no notice.
    alignment: Option<(String, NoticeAction)>,
    groups: Vec<Group>,
}

impl Content {
    /// The content as text, to paste into a spreadsheet as cells: the title
    /// and the lines under it, a line a fact (its label, a tab, its value
    /// and in parentheses its note), then a table of the junctions, a line
    /// each.
    fn text(&self) -> String {
        let mut lines = vec![self.title.clone()];
        lines.extend(self.sub.iter().filter(|s| !s.is_empty()).cloned());
        let (junctions, groups): (Vec<&Group>, Vec<&Group>) = self.groups.iter().partition(|g| g.name == "Junctions");
        for f in groups.iter().flat_map(|g| &g.facts) {
            let note = f.note.as_ref().map(|note| format!(" ({note})")).unwrap_or_default();
            lines.push(tab_row([&f.label, &(f.value.clone() + &note)]));
        }
        for group in junctions {
            // A head and the measures under it, a line; over them the
            // measures' names.
            let blocks: Vec<&[Fact]> = group.facts.chunk_by(|_, next| !next.head).collect();
            let heads = blocks[0][1..].iter().map(|f| f.label.as_str());
            lines.push(String::new());
            lines.push(tab_row(std::iter::once(group_label(group.name)).chain(heads)));
            lines.extend(blocks.iter().map(|b| tab_row(std::iter::once(&b[0].label).chain(b[1..].iter().map(|f| &f.value)))));
        }
        lines.join("\n") + "\n"
    }
}

/// The airfoils a report names of a stored mix, the heaviest.
const MIX_NAMED: usize = 5;

/// What a stored mix is made of: "A mix of 3 airfoils, 2 × 7 control
/// points: naca2412 0.500, naca0012 0.300, naca4415 0.200." The heaviest
/// first, [`MIX_NAMED`] of them, then how many more.
fn mix_words(counts: &str, sources: &[spline_airfoil_designer::project::MixSource]) -> String {
    let mut heaviest: Vec<_> = sources.iter().collect();
    heaviest.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    let parts = crate::mixing::made_of(heaviest.iter().take(MIX_NAMED).map(|m| (m.name.as_str(), m.weight))).join(", ");
    let more = sources.len().saturating_sub(MIX_NAMED);
    tf("plots-what-mix", &[("airfoils", count(sources.len())), ("counts", counts.into()), ("parts", parts.into()), ("more", count(more))])
}

/// A tolerance in its short form: "2e-06".
fn short(v: f64) -> String {
    number(v, ".3g")
}

fn yes_no(b: bool) -> &'static str {
    if b {
        s("plots-yes")
    } else {
        s("plots-no")
    }
}

impl App {
    /// The report column in `rect`: its tab row (Report and Points, the
    /// copy icon and the button that hides the column), then the tab.
    pub fn report_side(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        let tabs = Rect::from_min_size(rect.min, egui::vec2(rect.width(), size::BAR_HEIGHT));
        ui.painter().rect_filled(tabs, 0.0, p.frame);
        ui.painter().hline(tabs.x_range(), tabs.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
        let mut row = ui.new_child(
            egui::UiBuilder::new().max_rect(tabs.shrink2(egui::vec2(size::INSET, 2.0))).layout(Layout::left_to_right(Align::Center)),
        );
        let mut tab = self.report_tab;
        if widgets::caption_tabs(&mut row, &p, &mut tab, &report_tabs()) {
            self.unfold_sheet();
            self.set_report_tab(tab);
        }
        row.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
            if widgets::flat_icon_button(ui, &p, Glyph::ChevronRight, s("report-hide")).clicked() {
                self.set_report_column(false);
            }
            self.copy_icon(ui);
        });
        let content = rect.with_min_y(tabs.bottom());
        self.report_tab_content(ui, content);
    }

    /// The current tab of the report in `rect`: the report or the points.
    pub fn report_tab_content(&mut self, ui: &mut Ui, rect: Rect) {
        if rect.height() <= 1.0 {
            return;
        }
        let p = self.palette.clone();
        ui.painter().rect_filled(rect, 0.0, p.sheet);
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)));
        inside.set_clip_rect(rect.intersect(ui.clip_rect()));
        if self.report_tab == 0 {
            let c = self.report_content();
            // The header (the run, what it is, its verdict) is the first
            // part of the content: it scrolls away with the groups.
            let mut action = None;
            egui::ScrollArea::vertical().id_salt("report_tab").auto_shrink([false, false]).show(&mut inside, |ui| {
                egui::Frame::new().inner_margin(egui::Margin::same(size::INSET as i8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    action = report_header(ui, &p, &c);
                    self.report_groups(ui, &c);
                });
                widgets::keys_into_view(ui);
            });
            if let Some(action) = action {
                self.notice_action(action);
            }
        } else {
            egui::Frame::new().inner_margin(egui::Margin::same(size::INSET as i8)).show(&mut inside, |ui| {
                ui.set_min_size(ui.available_size());
                self.points_view(ui);
            });
        }
    }

    /// The copy icon of the report: it copies the current tab, the report
    /// as tab-separated lines or the table of points.
    pub fn copy_icon(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        if self.report_tab == 0 {
            let why = if self.fitting() {
                Some(crate::app::busy())
            } else {
                (!self.ensure_report_panel()).then(|| s("window-no-fit"))
            };
            let copy = widgets::copy_button(ui, &p, why, s("report-copy-tip"));
            if copy.clicked() && self.copy_report(ui.ctx()) {
                widgets::mark_copied(ui.ctx(), &copy);
            }
        } else {
            let table = self.point_table(self.point_kind + 1);
            let copy = widgets::copy_button(ui, &p, (table.len() == 0).then_some(table.hint), s("report-copy-table-tip"));
            if copy.clicked() && self.copy_points(ui.ctx(), &table) {
                widgets::mark_copied(ui.ctx(), &copy);
            }
        }
    }

    /// Chooses the report's tab, kept between sessions.
    pub fn set_report_tab(&mut self, tab: usize) {
        self.report_tab = tab.min(REPORT_TABS.len() - 1);
        self.store.set_int("report/tab", self.report_tab as i64);
    }

    /// Chooses the Points tab's table, kept between sessions.
    pub fn set_point_kind(&mut self, kind: usize) {
        self.point_kind = kind.min(POINT_KINDS.len() - 1);
        self.store.set_int("report/points", self.point_kind as i64);
    }

    /// Shows or hides the report column (View > Report column); kept
    /// between sessions. Hidden, its tabs are in the sheet's title row.
    pub fn set_report_column(&mut self, shown: bool) {
        self.report_column = shown;
        self.store.set_bool("panels/report", shown);
    }

    /// Whether a group of the report is open (kept between sessions).
    pub fn group_open(&self, name: &str) -> bool {
        let default = GROUPS.iter().find(|(n, _)| *n == name).is_some_and(|(_, open)| *open);
        self.store.bool(&format!("report/open/{name}"), default)
    }

    pub(crate) fn set_group_open(&mut self, name: &str, open: bool) {
        self.store.set_bool(&format!("report/open/{name}"), open);
    }

    /// Copies the shown report to the clipboard as text ([`Content::text`]).
    /// True when it is copied.
    pub fn copy_report(&mut self, ctx: &egui::Context) -> bool {
        if self.fitting() {
            self.set_status(crate::app::busy());
            return false;
        }
        if !self.ensure_report_panel() {
            return false;
        }
        let text = self.report_content().text();
        self.copied(ctx, text, t("plots-copied-report"))
    }

    /// The report panel of the shown fit, made when the fit changed; false
    /// without a fit.
    pub fn ensure_report_panel(&mut self) -> bool {
        let (Some(fit), Some(airfoil)) = (self.fit(), self.airfoil()) else {
            self.report_panel = None;
            return false;
        };
        let key = fit_key(fit);
        // Current while it is of this fit and its report is the fit's. A run
        // shown again brings a fresh copy of its stored report, which an
        // older project's may lack measures in: completed below, so the
        // verdict and the groups read the same report.
        if fit.report.as_ref().is_some_and(|r| self.report_panel.as_ref().is_some_and(|panel| panel.key == key && panel.report.same(r))) {
            return true;
        }
        let (curves, degree) = (fit.curves(), fit.degree);
        let mut report = fit.report.clone();
        let shape = if let Some(report) = &mut report {
            // A stored report is shown as it was measured, at once; only
            // what it lacks (a report of a file written before that was
            // measured, or of the import of formats 1 and 2) is measured
            // now, and curvature measures of an older measuring again, the
            // worst point on the airfoil's own points whatever cut is on
            // screen. The project gets those measures from the
            // background measuring ([`crate::measuring`]).
            let lacks = report.lacks_curvature() || report.lacks_shape() || report.worst_point.is_none();
            lacks.then(|| report.complete(&airfoil.outline.coordinates, &curves, degree, true)).flatten().map(Some)
        } else {
            // Against the tolerance the run was fitted to, as the background
            // measuring makes the report of a run that has none.
            let (tolerance, metric) = self.shown().zip(self.projects.file.as_ref()).map(|(run, file)| file.tolerance_of(run)).unwrap_or_default();
            let mut measured = fit_report_for(&airfoil.sections, fit, None, tolerance, metric);
            // The rounding is the file's, however the points are shown.
            measured.precision_floor = self.stored_outline().map(|o| precision_floor_in_chords(o.precision, o.chord_frame().length));
            report = Some(measured);
            None
        };
        let report = report.expect("made above");
        // Kept with the curve, so the verdict and the groups read it.
        self.keep_report(report.clone());
        let chord = Chord::of_curves(&curves);
        self.report_panel = Some(ReportPanel { key, report, shape, view: View::default(), chord });
        true
    }

    /// The run the report is of: the shown run, never another. Beside it
    /// the number of its search where the report is the search's: the
    /// search's row is the one row selected and the run is the fit that
    /// row stands for ([`crate::explorer::Projects::search_result`]).
    /// Another run shown while that row stays selected, such as a fit made
    /// after a click on it, is reported as itself.
    pub(crate) fn reported_run(&self) -> Option<(Option<u32>, &Run)> {
        let run = self.shown()?;
        let mut selected = self.projects.selected.iter();
        let search = match (selected.next(), selected.next()) {
            (Some(&Row::Search(s)), None) => {
                self.projects.search(s).and_then(|search| self.projects.search_result(search)).filter(|r| r.number == run.number).map(|_| s)
            }
            _ => None,
        };
        Some((search, run))
    }

    /// Whether a stored mix is on screen, not a running or failed fit:
    /// its points are points of its own curve, so nothing measured against
    /// them is shown.
    pub(crate) fn shows_mix(&self) -> bool {
        !self.fitting() && self.shown().is_some_and(Run::is_mix)
    }

    /// The tolerance the shown fit is measured against, with what it
    /// limits: its own, or its search's; a mix has none.
    pub(crate) fn tolerance_of(&self, report: &Report, run: Option<&Run>) -> Option<(f64, ToleranceMetric)> {
        if run.is_some_and(Run::is_mix) {
            return None;
        }
        if let Some(t) = report.tolerance.filter(|t| *t > 0.0) {
            return Some((t, report.tolerance_metric));
        }
        let search = run.and_then(|r| r.search).and_then(|s| self.projects.search(s))?;
        let t = search.tolerance();
        (t.is_finite() && t > 0.0).then_some((t, search.optimization_config.tolerance_metric))
    }

    /// Where the worst point is: "at x 0.570, lower side".
    fn worst_place(&self, report: &Report) -> Option<String> {
        self.worst_spot(report).map(|s| s.at())
    }

    /// Where the worst point is, for words to say.
    fn worst_spot(&self, report: &Report) -> Option<Spot> {
        let airfoil = self.airfoil()?;
        let i = report.worst_point.filter(|&i| i < airfoil.outline.coordinates.len())?;
        Some(spot_of(airfoil, &Place::Point(i)))
    }

    /// How far the curve runs back on itself between two neighbouring
    /// points at most, where it does: the first of the two, the distance in
    /// chords, and where that point is, for words to say.
    fn runs_back(&self, report: &Report) -> Option<(usize, f64, Spot)> {
        let airfoil = self.airfoil()?;
        let (i, distance) = report.run_back.flatten().filter(|&(i, _)| i < airfoil.outline.coordinates.len())?;
        Some((i, distance, spot_of(airfoil, &Place::Point(i))))
    }

    /// Each junction of `fit`, the shown fit, of `run`, the run it is of:
    /// where it is on the run's own cut, the continuity it was fitted
    /// with ([`Run::curve_continuity`]), whether Corners joined it, what
    /// the report measured there, and a jump that contradicts the
    /// continuity fitted ([`spline_airfoil_designer::analysis::JunctionReport::contradicts`]).
    pub(crate) fn junction_facts(&self, fit: &spline_airfoil_designer::models::FitResult, run: Option<&Run>) -> Vec<JunctionFact> {
        let sections = fit.section_control_points.len();
        let fitted = run.and_then(|r| r.curve_continuity()).unwrap_or_default();
        let report = fit.report.as_ref();
        let rows = report.map(|r| r.junction_rows(&measured_curves(fit, run))).unwrap_or_default();
        let measures = report.and_then(|r| r.fairness.as_ref()).map(|f| f.junctions.as_slice()).unwrap_or_default();
        // The outline's chord, whatever cut is on screen: it is of the
        // outline. The report gives the jumps in it.
        let chord = self.airfoil().map_or(ChordFrame::UNIT, |a| a.outline.chord_frame());
        let airfoil = self.airfoil().filter(|a| a.num_sections() == sections);
        // What the jumps are measured against, κ and dκ/ds where they are,
        // as the report keeps them; measured here only where it lacks them.
        let sizes = if measures.iter().any(|m| m.size.is_none()) { spline_airfoil_designer::analysis::junction_sizes(&fit.curves(), &chord) } else { Vec::new() };
        (0..sections.saturating_sub(1))
            .map(|k| {
                let fitted = fitted.get(k).copied();
                let jump = fitted.zip(measures.get(k)).and_then(|(fitted, m)| {
                    spline_airfoil_designer::analysis::JunctionReport { size: m.size.or(sizes.get(k).copied()), ..*m }.contradicts(fitted.order)
                });
                let caution = fitted.zip(jump).map(|(fitted, jump)| {
                    // In the readout's own form, as the measures under it.
                    let (id, by) = match jump {
                        Jump::Curvature(v) => ("plots-caution-curvature", v),
                        Jump::CurvatureSlope(v) => ("plots-caution-curvature-slope", v),
                    };
                    tf(id, &[("continuity", fitted.to_string().into()), ("jump", number(by, ".2e").into()), mix_arg(run)])
                });
                JunctionFact {
                    at: airfoil.and_then(|a| junction_place(a, k)).unwrap_or_else(|| (k + 1).to_string()),
                    fitted,
                    corner: airfoil.is_some_and(|a| a.cut.seams.get(k).is_some_and(|s| s.corner)),
                    measured: rows.get(k).cloned(),
                    caution,
                    jump,
                }
            })
            .collect()
    }

    /// The tolerance search that ended on `run`: the one fit of it that
    /// what it came to, its message and its reason are of. Not the last fit
    /// left where that one was deleted, which stands for the search in its
    /// row ([`crate::explorer::Projects::search_result`]).
    fn search_that_ended_on(&self, run: &Run) -> Option<&spline_airfoil_designer::project::Search> {
        self.projects.search(run.search?).filter(|s| s.ended_on == Some(run.number))
    }

    /// Why the fit on screen needs attention, the one judgement of the
    /// report's verdict and its notices: the lamp the log gives the
    /// reported row, a search's or a run's. The fit a search ended on
    /// without reaching its tolerance has the search's, too, where the run
    /// is reported as itself.
    pub(crate) fn attention(&self) -> Option<Attention> {
        let fit = self.fit()?;
        let Some((search, run)) = self.reported_run() else {
            return fit_attention(fit, fit.report.as_ref().and_then(|r| self.tolerance_of(r, None)));
        };
        if let Some(search) = search.and_then(|s| self.projects.search(s)) {
            return search_attention(search);
        }
        let own = run_attention(&run);
        let missed = self.search_that_ended_on(&run).and_then(search_attention).filter(|a| *a == Attention::Missed);
        own.filter(|a| matches!(a, Attention::Failed | Attention::Cancelled)).or(missed).or(own)
    }

    /// The notices of the shown fit (design language, Notices and adjustment
    /// notes), each with the fixes known to work: a tolerance below the data's
    /// rounding (Use Auto tolerance, where the fit meets it), a tolerance
    /// missed (Show the point, Use the next 1-2-5 step the fit meets as the
    /// tolerance, never below the rounding), a cancelled fit (Fit again).
    pub fn notices(&self) -> Vec<Notice> {
        let mut notices = Vec::new();
        if self.fitting() || self.fit_failed().is_some() {
            return notices;
        }
        let (Some(fit), Some(airfoil)) = (self.fit(), self.airfoil()) else { return notices };
        let Some(report) = fit.report.as_ref() else { return notices };
        let reported = self.reported_run();
        let run = reported.map(|(_, r)| r);
        let attention = self.attention();
        // The search this fit ended, whose words are of it.
        let search = run.and_then(|r| self.search_that_ended_on(r));
        if fit.cancelled || attention == Some(Attention::Cancelled) || search.is_some_and(|s| s.outcome.cancelled) {
            let row = |r: &Run| r.search.map(Row::Search).unwrap_or(Row::Run(r.number));
            let actions = run.map(|r| vec![(t("plots-fit-again"), NoticeAction::FitAgain(row(r)))]).unwrap_or_default();
            notices.push(Notice::new(t("plots-notice-cancelled"), actions));
            return notices;
        }
        // Another fit of a search was not made to keep its tolerance.
        let judged = search.is_some() || reported.as_ref().is_none_or(|(row, r)| row.is_some() || r.search.is_none());
        let tolerance = self.tolerance_of(report, run).filter(|_| judged);
        let floor = report.precision_floor.filter(|f| *f > 0.0);
        // A fit meets a tolerance offered as a search judges it: its curve
        // runs back on itself by no more either.
        let run_back = self.runs_back(report).map_or(0.0, |(_, distance, _)| distance);
        if let (Some((t, metric)), Some(floor)) = (tolerance, floor) {
            if t < floor {
                // Auto's tolerance, where the fit meets it. Where it misses
                // it, the miss offers one it meets.
                let auto = self.auto_tolerance().map(|(auto, _)| auto);
                let auto = auto.filter(|&auto| report.meets(auto, metric) && run_back <= auto);
                let args = [("tolerance", short(t).into()), ("decimals", self.file_decimals().into()), ("rounding", number(floor, ".2e").into())];
                notices.push(Notice::new(
                    tf("plots-notice-below-rounding", &args),
                    auto.map(|auto| (tf("plots-use-auto-tolerance", &[("tolerance", short(auto).into())]), NoticeAction::UseAutoTolerance)).into_iter().collect(),
                ));
            }
        }
        // The search's sentence is of the fit it ended on alone.
        let its_own = search.is_some() || run.is_none_or(|r| r.search.is_none());
        let back = run.and_then(|r| self.missed_by_run_back(report, r));
        if let Some((t, metric)) = tolerance.filter(|_| its_own && attention == Some(Attention::Missed)) {
            let counts = crate::sidebar::count_text(&fit.section_counts());
            // What is off, by how much, and the point to show: the run-back,
            // the largest deviation and where, or the RMS.
            let (off, reached, point, place) = match back {
                Some((i, distance, spot)) => ("back", distance, Some(i), Some(spot.near())),
                None => {
                    let worst = report.worst_point.filter(|&i| i < airfoil.outline.coordinates.len());
                    let place = self.worst_spot(report).map(|w| w.near());
                    match metric {
                        ToleranceMetric::MaxDeviation if place.is_some() => ("max-near", report.max_deviation, worst, place),
                        ToleranceMetric::MaxDeviation => ("max", report.max_deviation, worst, place),
                        ToleranceMetric::RmsDeviation => ("rms", report.rms_deviation, worst, place),
                    }
                }
            };
            let mut args = vec![
                ("tolerance", tolerance_text(t, reached).into()),
                ("counts", counts.as_str().into()),
                ("off", off.into()),
                ("deviation", deviation_text(reached, Some(t)).into()),
                ("place", place.unwrap_or_default().into()),
            ];
            let known = match search {
                Some(s) => {
                    args.push(("search", s.number.to_string().into()));
                    tf("plots-notice-search-missed", &args)
                }
                None => tf("plots-notice-fit-missed", &args),
            };
            // Why the search stopped, which the verdict does not say.
            let text = search.and_then(|s| search_reason(&s.outcome.message)).map(String::from).unwrap_or_default();
            let mut actions = Vec::new();
            if let Some(i) = point {
                actions.push((crate::i18n::t("plots-show-point"), NoticeAction::ShowPoint(i)));
            }
            // The next step the fit meets, at or above the rounding.
            let next = next_125(reached.max(run_back).max(floor.unwrap_or(0.0)));
            if next.is_finite() {
                actions.push((tf("plots-use-tolerance", &[("tolerance", short(next).into())]), NoticeAction::UseTolerance(next)));
            }
            notices.push(Notice { known, text, actions });
        }
        notices
    }

    /// Where `run` is the fit a search ended on without meeting its
    /// tolerance because it runs back on itself, whatever its deviation:
    /// how far, as [`Self::runs_back`] says it.
    fn missed_by_run_back(&self, report: &Report, run: &Run) -> Option<(usize, f64, Spot)> {
        let search = self.search_that_ended_on(run)?;
        SearchEnd::parse(&search.outcome.message).filter(|end| end.runs_back())?;
        self.runs_back(report)
    }

    /// What the report says of the shown run's curve where it offers to
    /// align the run to it (Align to curve): its chord is off (0, 0) to
    /// (1, 0) by more than the run's largest deviation, as the fit knows
    /// its curve no better, and more than the data's rounding (half a unit
    /// of their last decimal; 1e-12 is the map's own rounding). Only where
    /// the data lie at unit chord ([`ChordFrame::at_unit_chord`]): of
    /// points in their own units, the numbers would only say that the
    /// outline is not aligned. Never of a mix, which has no data its curve
    /// could lie off (its outline is points of that curve): where it lies
    /// is a fact of the report ([`chord_facts`]).
    pub fn align_offer(&self) -> Option<String> {
        if self.fitting() || self.fit_failed().is_some() || self.shown().is_none_or(|r| r.transform.is_some() || r.is_mix()) {
            return None;
        }
        let (fit, airfoil) = (self.fit().filter(|f| !f.cancelled)?, self.airfoil()?);
        let report = fit.report.as_ref()?;
        if !ChordFrame::at_unit_chord(&airfoil.outline.coordinates) {
            return None;
        }
        let key = fit_key(fit);
        let chord = match self.report_panel.as_ref().filter(|p| p.key == key) {
            Some(panel) => panel.chord,
            None => Chord::of_curves(&fit.curves()),
        };
        let rounding = (0.5 * 10f64.powi(-airfoil.outline.precision)).max(1e-12);
        chord_off(chord.as_ref()?, rounding.max(airfoil.outline.chord_frame().in_units(report.max_deviation)))
    }

    /// The settings of the run the notices are of, as Load settings loads
    /// them: a fit of a search's, its search's.
    fn notice_settings(&self) -> Option<Run> {
        let (_, run) = self.reported_run()?;
        match run.search.and_then(|s| self.projects.search(s)) {
            Some(search) => self.projects.search_as_run(search, false),
            None => Some(run.clone()),
        }
    }

    /// Does what a notice's action says.
    pub fn notice_action(&mut self, action: NoticeAction) {
        match action {
            NoticeAction::ShowPoint(i) => {
                self.pick_point(i, false);
                self.main_plot.show_place(i, 0.1);
                self.set_sheet_tab(crate::sheet::TAB_PROFILE);
            }
            // A tolerance for the shown run: its settings (its search's, for
            // a fit of a search) with that tolerance, as one undo step, so
            // that the next fit is that run again within it.
            NoticeAction::UseTolerance(t) => {
                let settings = self.notice_settings();
                self.as_one_step(|app| {
                    if let Some(run) = &settings {
                        app.settings.apply_run(run);
                    }
                    app.settings.tolerance_goal = true;
                    app.settings.auto_tolerance = false;
                    app.settings.tolerance = t;
                });
                self.set_status(tf("plots-status-tolerance-set", &[("tolerance", short(t).into())]));
            }
            NoticeAction::UseAutoTolerance => {
                let settings = self.notice_settings();
                self.as_one_step(|app| {
                    if let Some(run) = &settings {
                        app.settings.apply_run(run);
                    }
                    app.settings.tolerance_goal = true;
                    app.settings.auto_tolerance = true;
                    app.update_auto_tolerance();
                });
                self.set_status(tf("plots-status-tolerance-auto", &[("tolerance", short(self.settings.tolerance).into())]));
            }
            // The run's settings and their fit, at the end of the frame:
            // neither while a number field of the window's panels keeps a
            // text it cannot read, as Fit spline fits nothing then.
            NoticeAction::FitAgain(row) => self.fit_again_requested = Some(row),
            NoticeAction::AlignToCurve => self.align_shown_to_curve(),
            NoticeAction::Revert => self.revert_shown(),
            NoticeAction::RemoveUnfitted => self.change_mix(crate::mix::Mix::remove_unfitted),
            NoticeAction::MixSmoothFits => self.mix_smooth_fits(),
            NoticeAction::AdjustMix(run) => self.adjust_mix(run),
        }
    }

    /// The verdict of the shown fit; none without one or while fitting, and
    /// none of a mix, which was not fitted. Its lamp is the log's
    /// ([`Self::attention`]). With a tolerance its words compare the
    /// deviation it limits, also of a search's other fits, without a lamp;
    /// that a curve runs back on itself between two points is the Deviation
    /// group's caution, and the verdict's only where a search missed its
    /// tolerance by it.
    pub fn verdict(&self) -> Option<Verdict> {
        if self.fitting() {
            return None;
        }
        if let Some(e) = self.fit_failed() {
            let full = tf("plots-verdict-failed-full", &[("reason", crate::i18n::clause(e).trim_end_matches('.').into())]);
            let failed = t("plots-verdict-failed");
            return Some(Verdict { lamp: Some(Glyph::Cross), short: failed.clone(), shortest: Some(failed), full });
        }
        let fit = self.fit()?;
        let report = fit.report.as_ref()?;
        let run = self.reported_run().map(|(_, r)| r);
        if run.is_some_and(Run::is_mix) {
            return None;
        }
        let attention = self.attention();
        let lamp = attention.map(Attention::glyph);
        // Also of a search's row, whose lamp is the search's.
        if !report.max_deviation.is_finite() {
            let failed = t("plots-verdict-failed");
            return Some(Verdict { lamp, short: failed.clone(), shortest: lamp.map(|_| failed), full: t("plots-verdict-no-deviation") });
        }
        // What the lamp is for.
        let shortest = attention.map(|a| {
            t(match a {
                Attention::Missed => "plots-verdict-missed-shortest",
                Attention::NotConverged => "plots-verdict-not-converged",
                Attention::Failed => "plots-verdict-failed",
                Attention::Cancelled => "plots-verdict-cancelled",
            })
        });
        let md = number(report.max_deviation, ".2e");
        let at = self.worst_place(report);
        if fit.cancelled {
            return Some(Verdict {
                lamp,
                short: t("plots-verdict-cancelled"),
                shortest,
                full: tf("plots-verdict-cancelled-full", &[("count", crate::i18n::count(fit.num_evaluations))]),
            });
        }
        if let Some((tolerance, metric)) = self.tolerance_of(report, run) {
            let back = run.as_ref().and_then(|r| self.missed_by_run_back(report, r));
            let met = back.is_none() && report.meets(tolerance, metric);
            let (case, reached, place) = match (back, metric) {
                (Some((_, distance, spot)), _) => ("back", distance, Some(spot.near())),
                (None, ToleranceMetric::MaxDeviation) => (if at.is_some() { "max-at" } else { "max" }, report.max_deviation, at),
                (None, ToleranceMetric::RmsDeviation) => ("rms", report.rms_deviation, None),
            };
            let args = [
                ("metric", case.into()),
                ("tolerance", tolerance_text(tolerance, reached).into()),
                ("deviation", deviation_text(reached, Some(tolerance)).into()),
                ("place", place.unwrap_or_default().into()),
            ];
            let (mut brief, mut full) = if met {
                (tf("plots-verdict-within", &args), tf("plots-verdict-within-full", &args))
            } else {
                (tf("plots-verdict-missed", &args), tf("plots-verdict-missed-full", &args))
            };
            // Whether it converged is another matter: both are said.
            if !fit.converged {
                brief = tf("plots-verdict-and-not-converged", &[("verdict", brief.into())]);
                full = format!("{full} {}", t("plots-verdict-and-not-converged-full"));
            }
            return Some(Verdict { lamp, short: brief, shortest, full });
        }
        if !fit.converged {
            return Some(Verdict {
                lamp,
                short: t("plots-verdict-not-converged"),
                shortest,
                full: tf("plots-verdict-not-converged-full", &[("deviation", md.as_str().into())]),
            });
        }
        let rounding = report.precision_floor.filter(|f| *f > 0.0).map(|f| number(f, ".2e"));
        let case = match (at.is_some(), rounding.is_some()) {
            (false, false) => "plain",
            (true, false) => "at",
            (false, true) => "rounded",
            (true, true) => "at-rounded",
        };
        let args = [
            ("case", case.into()),
            ("deviation", md.as_str().into()),
            ("place", at.unwrap_or_default().into()),
            ("rounding", rounding.unwrap_or_default().into()),
        ];
        Some(Verdict { lamp, short: tf("plots-verdict-max", &[("deviation", md.as_str().into())]), shortest, full: tf("plots-verdict-max-full", &args) })
    }

    /// The Report tab's "what this run is" line.
    #[cfg(test)]
    pub fn report_what(&mut self) -> Option<String> {
        self.report_content().what
    }

    /// The Report tab's selection line and title.
    #[cfg(test)]
    pub fn report_head(&mut self) -> (Option<String>, String) {
        let c = self.report_content();
        (c.selection, c.title)
    }

    /// The Report tab's lines under its title: the airfoil and the date,
    /// then what its file says of it.
    #[cfg(test)]
    pub fn report_sub(&mut self) -> Vec<String> {
        self.report_content().sub
    }

    /// The facts (label, value) of the report's group `name`; None where
    /// the report has no such group.
    #[cfg(test)]
    pub fn report_facts(&mut self, name: &str) -> Option<Vec<(String, String)>> {
        let group = self.report_content().groups.into_iter().find(|g| g.name == name)?;
        Some(group.facts.into_iter().map(|f| (f.label, f.value)).collect())
    }

    /// What the Report tab says, gathered from the shown fit and its run.
    fn report_content(&mut self) -> Content {
        // Several rows selected: the report stays the shown run's, the
        // run the plots show, under a line that names the selection and
        // the runs compared with it.
        let selection = self.selection_line();
        let mut c = self.report_of_shown();
        c.selection = selection;
        c
    }

    /// The report of the shown fit and its run.
    fn report_of_shown(&mut self) -> Content {
        if self.fitting() {
            // From the job itself: the chart follows the live preview.
            let live = self.running.as_ref().map(|r| r.live());
            let mut facts = vec![fact(t("plots-fact-evaluations"), grouped(live.as_ref().map_or(0, |l| l.evaluations())))];
            if let Some(&(_, seconds, error)) = live.map(|l| l.history()).unwrap_or_default().last() {
                facts.push(fact(t("plots-fact-rms-error"), number(error, ".3e")));
                facts.push(fact(t("plots-fact-time"), format_duration(seconds)));
            }
            let summary = facts.iter().map(|f| format!("{} {}", f.label, f.value)).collect::<Vec<_>>().join(", ");
            return Content {
                title: t("plots-report-fitting"),
                what: Some(t("plots-report-fitting-what")),
                groups: vec![Group { name: "Solver", summary, facts, chart: Chart::Convergence, lead: None, caution: None }],
                ..Default::default()
            };
        }
        // A failed fit made no run to title: its verdict alone.
        if self.fit_failed().is_some() {
            return Content { verdict: self.verdict(), ..Default::default() };
        }
        if !self.ensure_report_panel() {
            // With nothing loaded the sheet's invitation is the one action
            // offered (design language, The frame): the column only says what it
            // is for.
            let what = if self.airfoil().is_some() { tf("plots-report-empty-airfoil", &[("runs", count(self.projects.runs().len()))]) } else { t("plots-report-empty") };
            return Content { what: Some(what), ..Default::default() };
        }
        let fit = self.fit().cloned().expect("a report has a fit");
        let report = self.report_panel.as_ref().expect("made above").report.clone();
        // An airfoil's shape has its chart.
        let shape_drawn = report.shape.is_some();
        let reported = self.reported_run();
        let (search_row, run) = match reported {
            Some((s, r)) => (s, Some(r)),
            None => (None, None),
        };
        let title = match (search_row, run) {
            (Some(s), _) => tf("plots-report-title-search", &[("search", s.to_string().into())]),
            (None, Some(r)) => tf("plots-report-title-run", &[("run", r.number.to_string().into())]),
            _ => t("plots-report-title-fit"),
        };
        let mut c = Content { title, ..Default::default() };
        // The airfoil on screen, whose fit this is, and the date; then what
        // its file says of it.
        let (name, description) = self.airfoil().map(|a| (a.outline.display_name().to_string(), a.outline.description().map(String::from))).unwrap_or_default();
        let date = run.map(|r| r.timestamp.chars().take(16).collect::<String>().replace('T', " ")).filter(|d| !d.is_empty());
        c.sub.push([Some(name), date].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "));
        if let Some(d) = description {
            c.sub.push(d);
        }
        // What this run is.
        let counts = crate::sidebar::count_text(&fit.section_counts());
        let tolerance = self.tolerance_of(&report, run);
        // What a tolerance keeps within it, as the messages choose it.
        let within = |metric: ToleranceMetric| match metric {
            ToleranceMetric::MaxDeviation => "max",
            ToleranceMetric::RmsDeviation => "rms",
        };
        let search = run.and_then(|r| r.search).and_then(|s| self.projects.search(s));
        c.what = match (search, run) {
            (Some(search), Some(run)) => {
                let ended_on = self.search_that_ended_on(run).is_some();
                // A search that could go lower fitted one control point fewer
                // too, and that fit missed; said while the project holds it.
                let count = |r: &Run| r.spline_config.num_control_points;
                let fewer = self.fits_of_search(search.number).any(|r| count(r) + 1 == count(run));
                let args = [
                    ("search", search.number.to_string().into()),
                    ("tolerance", short(search.tolerance()).into()),
                    ("metric", within(search.optimization_config.tolerance_metric).into()),
                    ("counts", counts.as_str().into()),
                    ("fewer", if fewer { "yes" } else { "no" }.into()),
                ];
                Some(match (ended_on, search.outcome.met) {
                    (true, true) => tf("plots-what-search-ended", &args),
                    (true, _) if fit.cancelled => tf("plots-what-search-cancelled", &args),
                    (true, _) if search.outcome.cancelled => {
                        // As the search judges a fit: its curve runs back by no more than the tolerance either.
                        let back = report.run_back.flatten().map_or(0.0, |(_, distance)| distance);
                        let met = tolerance.is_some_and(|(t, metric)| report.meets(t, metric) && back <= t);
                        tf(if met { "plots-what-search-cancelled-fewest" } else { "plots-what-search-cancelled-closest" }, &args)
                    }
                    (true, false) => tf("plots-what-search-not-reached", &args),
                    (false, _) => tf("plots-what-search-one-of", &args),
                })
            }
            _ => match tolerance {
                Some((tol, metric)) => Some(tf(
                    if report.meets(tol, metric) { "plots-what-tolerance-fit" } else { "plots-what-tolerance-fit-missed" },
                    &[("counts", counts.as_str().into()), ("metric", within(metric).into()), ("tolerance", short(tol).into())],
                )),
                None => Some(tf("plots-what-fixed-count-fit", &[("counts", counts.as_str().into())])),
            },
        };
        // A stored mix was not fitted: what it is made of.
        if let Some((run, sources)) = run.filter(|_| search_row.is_none()).and_then(|r| Some((r, r.sources()?))) {
            c.what = Some(mix_words(&counts, sources));
            c.mix = Some(run.number);
        }
        c.verdict = self.verdict();
        c.notices = self.notices();
        c.alignment = match self.shown().and_then(|r| r.aligned_to()) {
            Some(to) => {
                let to = if to == AlignTo::Data { "data" } else { "curve" };
                Some((tf("plots-shown-aligned", &[("to", to.into())]), NoticeAction::Revert))
            }
            None => self.align_offer().map(|text| (text, NoticeAction::AlignToCurve)),
        };
        // The search's own facts; its fits', the groups under it give.
        if let Some(search) = search_row.and_then(|s| self.projects.search(s)) {
            let result = t(if search.outcome.cancelled {
                "runlog-result-cancelled"
            } else if search.outcome.met {
                "runlog-result-within"
            } else {
                "runlog-result-not-reached"
            });
            let facts = vec![
                fact(t("runlog-info-target"), search.optimization_config.tolerance_metric.label()),
                fact(t("runlog-info-start-count"), search.spline_config.num_control_points.to_string()),
                fact(t("runlog-info-result"), result.clone()),
            ];
            c.groups.push(Group { name: "Search", summary: result, facts, chart: Chart::None, lead: None, caution: None });
        }
        // Deviation; none of a mix, which was fitted to no points.
        let mut deviation = vec![Fact {
            note: self.worst_place(&report),
            tip: s("report-max-dev-tip"),
            ..fact(t("plots-fact-max-deviation"), number(report.max_deviation, ".3e"))
        }];
        deviation.push(Fact {
            tip: s("report-rms-dev-tip"),
            ..fact(t("plots-fact-rms-deviation"), number(report.rms_deviation, ".3e"))
        });
        if report.section_max_deviation.len() > 1 {
            deviation.push(fact(
                t("plots-fact-max-per-section"),
                report.section_max_deviation.iter().map(|d| number(*d, ".2e")).collect::<Vec<_>>().join(", "),
            ));
        }
        if let Some((tol, metric)) = tolerance {
            // Of the deviation itself: a cancelled fit's last step may meet
            // it. In alert where the verdict's lamp is for it.
            let met = report.meets(tol, metric);
            let missed = self.attention() == Some(Attention::Missed);
            let label = if metric == ToleranceMetric::RmsDeviation { t("plots-fact-rms-tolerance") } else { t("plots-fact-tolerance") };
            let value = tf(if met { "plots-tolerance-met" } else { "plots-tolerance-not-met" }, &[("tolerance", short(tol).into())]);
            deviation.push(Fact { alert: !met && missed, ..fact(label, value) });
        }
        if let Some(floor) = report.precision_floor.filter(|f| *f > 0.0) {
            let value = tf("plots-rounding-decimals", &[("rounding", number(floor, ".2e").into()), ("decimals", self.file_decimals().into())]);
            // A tolerance below it asks the curve to follow the rounding.
            let below = tolerance.map(|(tol, _)| tol).filter(|tol| *tol < floor);
            deviation.push(Fact {
                tip: s("plots-fact-rounding-tip"),
                note: below.map(|tol| tf("plots-rounding-tolerance-below", &[("tolerance", short(tol).into())])),
                alert: below.is_some(),
                ..fact(t("plots-fact-rounding"), value)
            });
        }
        // A curve that runs back on itself between two points, which the
        // distances at the points do not show.
        let caution = self.runs_back(&report).map(|(_, distance, spot)| {
            let caution = tf("plots-caution-runs-back", &[("distance", number(distance, ".2e").into())]);
            deviation.push(Fact {
                note: Some(tf("plots-runs-back-after", &[("place", spot.at().into())])),
                alert: true,
                caution: Some(caution.clone()),
                ..fact(t("plots-fact-runs-back"), number(distance, ".3e"))
            });
            caution
        });
        if !run.is_some_and(Run::is_mix) {
            c.groups.push(Group {
                name: "Deviation",
                summary: tf("plots-deviation-summary", &[("deviation", number(report.max_deviation, ".2e").into())]),
                facts: deviation,
                chart: Chart::None,
                lead: None,
                caution,
            });
        }
        // Fairness and the junctions.
        if let Some(f) = &report.fairness {
            let summary = match f.inflections {
                Some(i) => tf("plots-fairness-summary", &[("extrema", count(f.curvature_extrema)), ("inflections", count(i))]),
                None => tf("plots-fairness-summary-uncounted", &[("extrema", count(f.curvature_extrema))]),
            };
            let inflections = f.inflections.map_or_else(|| t("plots-not-counted"), |i| i.to_string());
            let facts = vec![
                fact(t("plots-fact-curvature-extrema"), f.curvature_extrema.to_string()),
                fact(t("plots-fact-inflections"), inflections),
                fact(t("plots-fact-max-curvature"), number(f.max_curvature, ".4g")),
                fact(t("plots-fact-roughness"), number(f.roughness, ".4g")),
            ];
            c.groups.push(Group { name: "Fairness", summary, facts, chart: Chart::None, lead: None, caution: None });
            let junctions: Vec<JunctionFact> = self.junction_facts(&fit, run).into_iter().filter(|j| j.measured.is_some()).collect();
            if !junctions.is_empty() {
                let fitted = run.and_then(|r| r.curve_continuity()).unwrap_or_default();
                let mut facts = Vec::new();
                for j in &junctions {
                    // A block a junction: "Junction at the nose, fitted G3"
                    // (of a mix "Junction at the nose, C3"), with the lamp
                    // where a jump contradicts it.
                    let head = match &j.fitted {
                        Some(f) => tf("plots-junction-head-fitted", &[("place", j.at.as_str().into()), ("continuity", f.to_string().into()), mix_arg(run)]),
                        None => tf("plots-junction-head", &[("place", j.at.as_str().into())]),
                    };
                    facts.push(Fact { head: true, caution: j.caution.clone(), ..fact(head, "") });
                    // The value that contradicts it in alert, alone of the four.
                    let rows = [
                        (s("plots-fact-gap"), false),
                        (s("plots-fact-tangent-angle"), false),
                        (s("plots-fact-curvature-jump"), matches!(j.jump, Some(Jump::Curvature(_)))),
                        (s("plots-fact-curvature-slope-jump"), matches!(j.jump, Some(Jump::CurvatureSlope(_)))),
                    ];
                    for ((label, alert), value) in rows.into_iter().zip(&j.measured.as_ref().unwrap()[1..]) {
                        facts.push(Fact { alert, ..fact(label, value.clone()) });
                    }
                }
                let n = junctions.len();
                // Closed, its head keeps a caution in view: the lamp, how
                // many jump, and on hover what was found where.
                let cautioned: Vec<&JunctionFact> = junctions.iter().filter(|j| j.caution.is_some()).collect();
                let id = match (n, cautioned.len()) {
                    (_, 0) => "plots-junctions-summary",
                    // Short, to stay whole in the head: the tooltip says
                    // what jumps, by how much.
                    (1, _) => "plots-junctions-summary-jumps",
                    (_, _) => "plots-junctions-summary-some-jump",
                };
                let how = match run {
                    _ if fitted.is_empty() => "no",
                    Some(r) if r.is_mix() => "mix",
                    _ => "yes",
                };
                let args = [
                    ("count", count(n)),
                    ("fitted", how.into()),
                    ("continuity", crate::sidebar::continuity_words(&fitted).into()),
                    ("jumped", count(cautioned.len())),
                ];
                let summary = tf(id, &args);
                let caution = match cautioned.as_slice() {
                    [] => None,
                    [one] => one.caution.clone(),
                    several => Some(
                        several
                            .iter()
                            .map(|j| tf("plots-junction-caution", &[("place", j.at.as_str().into()), ("caution", j.caution.as_deref().unwrap_or("").into())]))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    ),
                };
                c.groups.push(Group { name: "Junctions", summary, facts, chart: Chart::None, lead: None, caution });
            }
        }
        // The curve as fitted.
        let optimizer = run.map(|r| r.method_name()).unwrap_or("");
        let mut curve = Vec::new();
        if !optimizer.is_empty() {
            curve.push(fact(t("plots-fact-optimizer"), optimizer));
        }
        curve.push(fact(t("plots-fact-degree"), fit.degree.to_string()));
        let chain = (fit.section_counts().len() > 1).then(|| tf("plots-in-the-chain", &[("count", count(report.control_points))]));
        curve.push(Fact { note: chain, ..fact(t("plots-fact-control-points"), counts.clone()) });
        if !report.section_interior_knots.is_empty() {
            let knots = report.section_interior_knots.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
            curve.push(fact(t("plots-fact-interior-knots"), knots));
        }
        if let Some(r) = run {
            if let Some(junctions) = r.curve_continuity().filter(|j| !j.is_empty()) {
                // As the log's column of it: the log's Continuity is what the
                // run was set to.
                curve.push(Fact { tip: s("core-column-per-junction-tip"), ..fact(t("core-column-per-junction"), junctions_text(&junctions, ", ")) });
            }
            if let Some(chord) = self.report_panel.as_ref().and_then(|panel| panel.chord).filter(|_| r.is_mix()) {
                curve.extend(chord_facts(&chord));
            }
            if let Some(options) = r.options() {
                curve.push(fact(t("plots-fact-g0-at-corners"), yes_no(r.spline_config.split_at_corners)));
                // Only where the fit read it: Direct LSQ fairs with a
                // weight of its own.
                if options.optimizer.reads_smoothing() {
                    curve.push(fact(t("plots-fact-smoothing"), number(options.smoothing_weight, ".3g")));
                }
            }
        }
        // The optimizer (a name), the degree and the counts; the counts
        // are never empty.
        let degree = fit.degree.to_string();
        let summary = if optimizer.is_empty() {
            tf("plots-curve-summary", &[("degree", degree.into()), ("counts", counts.as_str().into())])
        } else {
            tf("plots-curve-summary-optimizer", &[("optimizer", optimizer.into()), ("degree", degree.into()), ("counts", counts.as_str().into())])
        };
        c.groups.push(Group { name: "Curve", summary, facts: curve, chart: Chart::None, lead: None, caution: None });
        // The shape.
        if let Some(s) = &report.shape {
            let mut facts = vec![
                fact(t("plots-fact-max-thickness"), share_at_chord(s.max_thickness, s.max_thickness_x, 3)),
                fact(t("plots-fact-max-camber"), share_at_chord(s.max_camber, s.max_camber_x, 3)),
            ];
            if let Some(r) = report.fairness.as_ref().and_then(|f| f.leading_edge_radius) {
                facts.push(fact(t("plots-fact-leading-edge-radius"), radius_text(r, ".6g")));
            }
            let args = [
                ("thickness", fixed(100.0 * s.max_thickness, 1).into()),
                ("x", fixed(100.0 * s.max_thickness_x, 1).into()),
                ("camber", fixed(100.0 * s.max_camber, 1).into()),
            ];
            let summary = tf("plots-shape-summary", &args);
            c.groups.push(Group { name: "Shape", summary, facts, chart: if shape_drawn { Chart::Shape } else { Chart::None }, lead: None, caution: None });
        }
        // Nothing solved a mix: it has no Solver group, as a fit without
        // junctions has no Junctions group.
        if run.is_some_and(Run::is_mix) {
            return c;
        }
        // The solver: the convergence chart first, which with a search's row
        // selected is of the search's fits ([`App::history_of`]): so are
        // their number, their evaluations and their time.
        let (fits, evaluations, seconds) = match search_row {
            Some(s) => {
                let results = || self.fits_of_search(s).map(|r| &r.result);
                let (evaluations, seconds) = (results().map(|r| r.num_evaluations).sum(), results().map(|r| r.elapsed_seconds).sum());
                (Some(results().count()), evaluations, seconds)
            }
            None => (None, fit.num_evaluations, fit.elapsed_seconds),
        };
        let args = [
            ("optimizer", optimizer.into()),
            ("evaluations", count(evaluations)),
            ("converged", if fit.converged { "yes" } else { "no" }.into()),
        ];
        let lead = tf(if optimizer.is_empty() { "plots-solver-lead" } else { "plots-solver-lead-optimizer" }, &args);
        let mut facts: Vec<Fact> = fits.map(|n| fact(t("plots-fact-fits"), grouped(n))).into_iter().collect();
        facts.extend([
            fact(t("plots-fact-evaluations"), grouped(evaluations)),
            fact(t("plots-fact-time"), format_duration(seconds)),
            fact(t("plots-fact-converged"), yes_no(fit.converged)),
        ]);
        c.groups.push(Group { name: "Solver", summary: lead.clone(), facts, chart: Chart::Convergence, lead: Some(lead), caution: None });
        c
    }

    /// The Report tab's groups, under its header.
    fn report_groups(&mut self, ui: &mut Ui, c: &Content) {
        let p = self.palette.clone();
        let width = ui.available_width().max(0.0);
        for group in &c.groups {
            ui.add_space(size::INSET);
            let mut open = self.group_open(group.name);
            if group_head(ui, &p, group, &mut open, width) {
                self.set_group_open(group.name, open);
            }
            if !open {
                continue;
            }
            ui.add_space(size::CONTROL_GAP);
            if group.chart == Chart::Convergence {
                self.convergence_chart(ui, width);
            }
            if let Some(lead) = &group.lead {
                ui.add_space(size::CONTROL_GAP);
                ui.add(egui::Label::new(RichText::new(lead).color(p.ink)).wrap());
                ui.add_space(size::CONTROL_GAP);
            }
            for f in &group.facts {
                fact_row(ui, &p, f, width);
            }
            if group.chart == Chart::Shape {
                ui.add_space(size::CONTROL_GAP);
                // As tall as its y title, three major ticks and its key need.
                let height = self.report_panel.as_ref().map_or(0.0, |panel| crate::plots::shape_height(ui, &p, &panel.view, width));
                let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
                // Measured the first time it is drawn.
                if self.report_panel.as_ref().is_some_and(|panel| panel.shape.is_none()) {
                    let shape = self.fit().and_then(|f| spline_airfoil_designer::bspline_varpro::airfoil::thickness_and_camber(&f.curves()).ok());
                    if let Some(panel) = self.report_panel.as_mut() {
                        panel.shape = Some(shape);
                    }
                }
                if let Some(panel) = self.report_panel.as_mut() {
                    panel.view.in_page = true;
                    if let Some(shape) = panel.shape.as_ref().and_then(Option::as_ref) {
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                        shape_plot(&mut child, &p, shape, &mut panel.view, self.zoom_ms);
                    }
                }
            }
        }
    }

    /// The convergence chart of the shown run (live while fitting), and
    /// under it its two choices.
    fn convergence_chart(&mut self, ui: &mut Ui, width: f32) {
        let p = self.palette.clone();
        let width = width.max(0.0);
        // As tall as its y title and three major ticks need.
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, self.loss().height(ui, width)), Sense::hover());
        // What of it is in view (the tests read it).
        let seen = rect.intersect(ui.clip_rect());
        self.convergence_seen = (seen.is_positive()).then_some(seen);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        self.draw_loss(&mut child, &p);
        ui.add_space(size::CONTROL_GAP);
        // Their labels have no more room than they need, so the choices'
        // words fit their cells in the narrowest column.
        let font = egui::FontId::proportional(typeface::BASE);
        let labels = [s("plots-loss-x-axis"), s("plots-loss-log-scale")];
        let label_width = labels.iter().map(|l| crate::fonts::layout_width(ui, l, &font)).fold(0.0, f32::max).ceil();
        let control = (width - label_width - size::LABEL_GAP).max(0.0);
        let row = |ui: &mut Ui, label: &str, add: &mut dyn FnMut(&mut Ui)| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = size::LABEL_GAP;
                ui.set_min_height(size::CONTROL_HEIGHT);
                let (r, _) = ui.allocate_exact_size(egui::vec2(label_width, size::CONTROL_HEIGHT), Sense::hover());
                ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, label, font.clone(), p.pencil);
                widgets::named_by(ui, label, |ui| add(ui));
            });
        };
        let (mut x, mut log) = (self.loss().x_axis, self.loss().log_mode);
        let mut changed = false;
        let loss_x = loss_x();
        row(ui, labels[0], &mut |ui| {
            let items = [(0, loss_x[0], s("report-loss-x-evaluations-tip")), (1, loss_x[1], s("report-loss-x-time-tip"))];
            changed |= widgets::segmented(ui, &p, &mut x, &items, control);
        });
        if changed {
            self.set_loss_axes(x, log);
        }
        ui.add_space(size::CONTROL_GAP);
        let mut changed = false;
        let loss_log = loss_log();
        row(ui, labels[1], &mut |ui| {
            let items = [
                (0, loss_log[0], s("report-log-none-tip")),
                (1, loss_log[1], s("report-log-x-tip")),
                (2, loss_log[2], s("report-log-y-tip")),
                (3, loss_log[3], s("report-log-both-tip")),
            ];
            changed |= widgets::segmented(ui, &p, &mut log, &items, control);
        });
        if changed {
            self.set_loss_axes(x, log);
        }
    }
}

/// The Report tab's header: the run's title and sub-lines, what it is, and
/// its verdict.
fn report_header(ui: &mut Ui, p: &Palette, c: &Content) -> Option<NoticeAction> {
    ui.spacing_mut().item_spacing.y = 0.0;
    // Over the run, what is selected and compared with it: wrapped, as it
    // names every run drawn.
    if let Some(line) = &c.selection {
        ui.add(egui::Label::new(RichText::new(line).color(p.pencil)).wrap());
        if !c.title.is_empty() {
            ui.add_space(size::LABEL_GAP);
        }
    }
    if !c.title.is_empty() {
        widgets::cut_label(ui, RichText::new(&c.title).font(crate::fonts::bold_id(typeface::TITLE)).color(p.ink), "");
    }
    for line in &c.sub {
        ui.add(egui::Label::new(RichText::new(line).color(p.pencil)).truncate());
    }
    let reading = |text: &str, color| RichText::new(text).size(typeface::READING).color(color);
    if let Some(what) = &c.what {
        if !c.title.is_empty() || c.selection.is_some() {
            ui.add_space(size::LABEL_GAP);
        }
        ui.add(egui::Label::new(reading(what, p.ink)).wrap());
    }
    let mut chosen = None;
    if let Some(run) = c.mix {
        let action = NoticeAction::AdjustMix(run);
        ui.add_space(size::CONTROL_GAP);
        if widgets::push_button(ui, p, true, &crate::i18n::unmarked("mixing-menu-adjust")).on_hover_text(action.tooltip().unwrap_or_default()).clicked() {
            chosen = Some(action);
        }
    }
    if let Some(v) = &c.verdict {
        ui.add_space(size::LABEL_GAP);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = size::CELL_PADDING;
            if let Some(lamp) = v.lamp {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(size::LAMP, typeface::READING_LINE), Sense::hover());
                lamp.paint_lamp(ui.painter(), p, rect.center());
            }
            ui.add(egui::Label::new(reading(&v.full, p.ink)).wrap());
        });
    }
    for notice in &c.notices {
        ui.add_space(size::LABEL_GAP);
        chosen = chosen.or(notice_block(ui, p, notice, None));
    }
    // After the notices: a fix of the fit comes first.
    if let Some((text, action)) = &c.alignment {
        ui.add_space(size::LABEL_GAP);
        ui.add(egui::Label::new(reading(text, p.ink)).wrap());
        ui.add_space(size::CONTROL_GAP);
        let label = if *action == NoticeAction::Revert { s("plots-revert").to_string() } else { crate::i18n::unmarked("actions-align-menu-curve") };
        if widgets::push_button(ui, p, true, &label).on_hover_text(action.tooltip().unwrap_or_default()).clicked() {
            chosen = Some(*action);
        }
    }
    chosen
}

/// How tall [`notice_block`] draws `notice` at most `width` wide (its
/// text cut at `rows` lines), measured as it lays it out: what a floating
/// notice needs to stand whole inside the profile.
pub fn notice_height(ui: &Ui, notice: &Notice, width: f32, rows: Option<usize>) -> f32 {
    let width = width - size::NOTICE_BAR - size::LABEL_GAP;
    let mut job = egui::text::LayoutJob::single_section(notice.text.clone(), egui::TextFormat::simple(egui::FontId::proportional(typeface::READING), egui::Color32::PLACEHOLDER));
    job.wrap = egui::text::TextWrapping { max_width: width, max_rows: rows.unwrap_or(usize::MAX), ..Default::default() };
    let text = ui.painter().layout_job(job).size().y;
    let mut button_rows = 0;
    let mut used = f32::INFINITY;
    for (label, _) in &notice.actions {
        let w = widgets::push_button_width(ui, label);
        if used + size::CONTROL_GAP + w > width {
            button_rows += 1;
            used = w;
        } else {
            used += size::CONTROL_GAP + w;
        }
    }
    text + button_rows as f32 * (size::CONTROL_GAP + size::CONTROL_HEIGHT)
}

/// A notice: a 3-point alert bar at its left, its text in Reading ink
/// (at most `rows` lines, whole on hover), then its actions as secondary
/// buttons; the action chosen.
pub fn notice_block(ui: &mut Ui, p: &Palette, notice: &Notice, rows: Option<usize>) -> Option<NoticeAction> {
    let mut chosen = None;
    let bar = size::NOTICE_BAR;
    let inner = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(bar + size::LABEL_GAP);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let width = ui.available_width();
            let mut job = egui::text::LayoutJob::single_section(
                notice.text.clone(),
                egui::TextFormat::simple(egui::FontId::proportional(typeface::READING), p.ink),
            );
            job.wrap = egui::text::TextWrapping { max_width: width, max_rows: rows.unwrap_or(usize::MAX), ..Default::default() };
            let galley = ui.painter().layout_job(job);
            // (Cut short, the label says the whole text on hover.)
            if !notice.text.is_empty() {
                ui.add(egui::Label::new(galley).selectable(rows.is_none()));
            }
            if !notice.actions.is_empty() {
                // Rows of whole buttons, as many to a row as fit: laid out
                // here, so a measuring pass gets the same rows.
                let mut rows: Vec<Vec<&(String, NoticeAction)>> = Vec::new();
                let mut used = f32::INFINITY;
                for item in &notice.actions {
                    let w = widgets::push_button_width(ui, &item.0);
                    if used + size::CONTROL_GAP + w > width {
                        rows.push(Vec::new());
                        used = w;
                    } else {
                        used += size::CONTROL_GAP + w;
                    }
                    rows.last_mut().unwrap().push(item);
                }
                for (k, row) in rows.into_iter().enumerate() {
                    if k > 0 || !notice.text.is_empty() {
                        ui.add_space(size::CONTROL_GAP);
                    }
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        for (label, action) in row {
                            let mut button = widgets::push_button(ui, p, true, label);
                            if let Some(tip) = action.tooltip() {
                                button = button.on_hover_text(tip);
                            }
                            if button.clicked() {
                                chosen = Some(*action);
                            }
                        }
                    });
                }
            }
        });
    });
    let r = inner.response.rect;
    ui.painter().rect_filled(Rect::from_min_size(r.min, egui::vec2(bar, r.height())), 0.0, p.alert);
    chosen
}

/// A group's head: a disclosure chevron and its name in Base Bold; closed,
/// its values follow in pencil, after the hollow-triangle lamp in alert
/// where a fact inside needs caution (what it is on hover); cut short,
/// they are whole on hover. True when it was opened or closed.
fn group_head(ui: &mut Ui, p: &Palette, group: &Group, open: &mut bool, width: f32) -> bool {
    let (name, summary) = (group_label(group.name), group.summary.as_str());
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width.max(0.0), size::CONTROL_HEIGHT), Sense::click());
    let mut response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    // With the keys, a border in the edge grey, as a field's.
    if response.has_focus() {
        ui.painter().add(crate::widgets::focus_border(p, rect, egui::CornerRadius::ZERO, p.frame));
    }
    let glyph = if *open { Glyph::ChevronDown } else { Glyph::ChevronRight };
    glyph.paint(ui.painter(), egui::pos2(rect.left() + size::GLYPH / 2.0, rect.center().y), size::GLYPH, p.ink);
    let name_at = egui::pos2(rect.left() + size::GLYPH + size::CONTROL_GAP, rect.center().y);
    let galley = ui.painter().layout_no_wrap(name.to_string(), crate::fonts::bold_id(typeface::BASE), p.ink);
    let name_width = galley.size().x;
    ui.painter().galley(name_at - egui::vec2(0.0, galley.size().y / 2.0), galley, p.ink);
    if !*open && !summary.is_empty() {
        let mut left = name_at.x + name_width + size::LABEL_GAP;
        if let Some(caution) = &group.caution {
            Glyph::LampNotConverged.paint_lamp(ui.painter(), p, egui::pos2(left + size::LAMP / 2.0, rect.center().y));
            left += size::LAMP + size::CONTROL_GAP;
            response = response.on_hover_text(caution.as_str());
        }
        let at = egui::pos2(left, rect.center().y);
        if crate::widgets::line_in(ui.painter(), at, rect.right() - left, summary, egui::FontId::proportional(typeface::BASE), p.pencil).elided {
            response = response.on_hover_text(summary);
        }
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, *open, name));
    if response.clicked() {
        *open = !*open;
        return true;
    }
    false
}

/// A fact: its label in pencil in the label column, its value in ink
/// (selectable), and a note under the value. A label longer than its
/// column wraps there (never into the value, never cut short), clear of
/// the alert bar. A caution is said on hover of the label and the value.
fn fact_row(ui: &mut Ui, p: &Palette, f: &Fact, width: f32) {
    let line = typeface::BASE_LINE + 7.0;
    if f.head {
        ui.add_space(size::CONTROL_GAP);
        ui.scope(|ui| {
            ui.set_max_width(width.max(0.0));
            let Some(caution) = &f.caution else {
                ui.add(egui::Label::new(RichText::new(&f.label).color(p.ink)).wrap());
                return;
            };
            // Cautioned: the hollow-triangle lamp in alert before it, the
            // sentence of what was found on hover.
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                let (r, lamp) = ui.allocate_exact_size(egui::vec2(size::LAMP, typeface::BASE_LINE), Sense::hover());
                Glyph::LampNotConverged.paint_lamp(ui.painter(), p, r.center());
                lamp.on_hover_text(caution);
                ui.add(egui::Label::new(RichText::new(&f.label).color(p.ink)).wrap()).on_hover_text(caution);
            });
        });
        return;
    }
    let pad = (line - typeface::BASE_LINE) / 2.0;
    let label = ui.painter().layout(
        f.label.clone(),
        egui::FontId::proportional(typeface::BASE),
        p.pencil,
        size::REPORT_LABEL - size::LABEL_GAP - size::CONTROL_GAP,
    );
    let top = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (r, response) = ui.allocate_exact_size(egui::vec2(size::REPORT_LABEL, line.max(label.size().y + 2.0 * pad)), Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &f.label));
        // Its first line level with the value's.
        ui.painter().galley(r.min + egui::vec2(0.0, pad), label, p.pencil);
        if let Some(caution) = &f.caution {
            response.on_hover_text(caution);
        } else if !f.tip.is_empty() {
            response.on_hover_text(f.tip);
        }
        ui.vertical(|ui| {
            ui.set_width((width - size::REPORT_LABEL).max(0.0));
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space((line - typeface::BASE_LINE) / 2.0);
            let color = if f.alert { p.alert } else { p.ink };
            let value = ui.add(egui::Label::new(RichText::new(&f.value).color(color)).selectable(true).wrap());
            if let Some(caution) = &f.caution {
                value.on_hover_text(caution);
            }
            if let Some(note) = &f.note {
                ui.add(egui::Label::new(RichText::new(note).size(typeface::MICRO).color(p.pencil)).wrap());
            }
        });
    });
    // A value that needs attention is marked at its left by a notice's bar.
    if f.alert {
        let r = top.response.rect;
        let bar = Rect::from_min_size(egui::pos2(r.left() + size::REPORT_LABEL - size::LABEL_GAP, r.top() + size::CONTROL_GAP), egui::vec2(size::NOTICE_BAR, r.height() - 2.0 * size::CONTROL_GAP));
        ui.painter().rect_filled(bar, 0.0, p.alert);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spline_airfoil_designer::geometry::{cut_into_sections_by, Cut, Split, Ties};

    /// The values of a closed group that its head cuts short are whole on
    /// hover; those that fit say nothing more (review finding 502).
    #[test]
    fn a_closed_group_s_values_cut_short_are_whole_on_hover() {
        use egui_kittest::kittest::Queryable;
        let summary = "VarPro LM, degree 5, 2 × 10 control points";
        for (width, cut) in [(160.0, true), (600.0, false)] {
            let p = Palette::new(true, 0);
            let group = Group { name: "Curve", summary: summary.into(), facts: vec![], chart: Chart::None, lead: None, caution: None };
            let mut fonts = false;
            let mut h = egui_kittest::Harness::new_ui(move |ui| match std::mem::replace(&mut fonts, true) {
                // (The fonts are there from the next frame on.)
                false => ui.ctx().set_fonts(crate::fonts::definitions(true)),
                true => drop(group_head(ui, &p, &group, &mut false, width)),
            });
            h.run_steps(2);
            h.get_by_label("Curve").hover();
            h.run_steps(60);
            assert_eq!(h.query_by_label(summary).is_some(), cut, "{width}");
        }
    }

    /// A place is described beside the nose of the cut its run was fitted
    /// on: a run imported from formats 1 and 2 on an outline whose nose
    /// points tie has its junction at the first listed of them, which is
    /// at the nose, as it was described before; the outline cut now has
    /// its nose between them, and the same point is on the upper side.
    #[test]
    fn a_place_is_beside_the_nose_of_its_cut() {
        let mut points = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("0012", true).unwrap().points(81);
        points.remove(80);
        let today = AirfoilData::new(points.clone(), 2, "", "", 6).unwrap();
        let (_, junctions, seams) = cut_into_sections_by(&points, Split::from(2), Ties::First, None).unwrap();
        let imported = today.outline.with_cut(&Cut { junctions, seams }, Split::from(2)).unwrap();
        assert_eq!(place_of(&imported, &Place::Point(79)), "at the nose");
        assert_eq!(place_of(&imported, &Place::Point(80)), "at x 0.000, lower side");
        assert_eq!(place_of(&today, &Place::Point(79)), "at x 0.000, upper side");
        assert_eq!(place_of(&today, &today.cut.junctions[0]), "at the nose");
    }

    /// The offer to align a run says what of the fitted curve's chord is
    /// off (0, 0) to (1, 0) by more than what it is compared with (the
    /// clauses joined with commas and a final "and"), of the length by how
    /// much, never "1 long", and nothing within it. The message log says
    /// all three values before.
    #[test]
    fn a_chord_is_off_only_above_what_it_is_compared_with() {
        use spline_airfoil_designer::Vec2;
        let chord = |le: (f64, f64), te: (f64, f64)| Chord { leading: Vec2::new(le.0, le.1), trailing: Vec2::new(te.0, te.1) };
        let rounding = 5e-7;
        assert_eq!(chord_off(&chord((0.0, 0.0), (1.0, 0.0)), rounding), None);
        assert_eq!(chord_off(&chord((4e-7, -2e-7), (1.0 + 3e-7, 2e-7)), rounding), None);
        // Each part within the rounding, the trailing edge's two together
        // too: nothing the data can tell.
        assert_eq!(chord_off(&chord((0.0, 0.0), (1.0 + 4e-7, 4e-7)), rounding), None);
        assert_eq!(
            chord_off(&chord((0.0, 6e-7), (1.0, 6e-7)), rounding).as_deref(),
            Some("On the fitted curve, the nose is 6e-07 from (0,\u{a0}0). Align to curve transforms this run only.")
        );
        assert_eq!(
            chord_off(&chord((-4.6e-4, 0.0043), (1.0, 0.0)), rounding).as_deref(),
            Some("On the fitted curve, the nose is 0.00432 from (0,\u{a0}0), the chord is 0.246 degrees off level and 0.000469 too long. Align to curve transforms this run only.")
        );
        assert_eq!(
            chord_off(&chord((0.0, 0.001), (1.5, 0.001)), rounding).as_deref(),
            Some("On the fitted curve, the nose is 0.001 from (0,\u{a0}0) and the chord is 0.5 too long. Align to curve transforms this run only.")
        );
        assert_eq!(
            chord_off(&chord((0.0, 0.0), (1.000002, 0.0)), rounding).as_deref(),
            Some("On the fitted curve, the chord is 2e-06 too long. Align to curve transforms this run only.")
        );
        assert_eq!(
            chord_off(&chord((0.0, 0.0), (0.996, 0.0)), rounding).as_deref(),
            Some("On the fitted curve, the chord is 0.004 too short. Align to curve transforms this run only.")
        );
        assert_eq!(chord_off(&chord((0.0, 0.0), (0.996, 0.0)), 0.005), None);
        let (sin, cos) = 2f64.to_radians().sin_cos();
        assert_eq!(
            chord_off(&chord((0.0, 0.0), (cos, sin)), rounding).as_deref(),
            Some("On the fitted curve, the chord is 2 degrees off level. Align to curve transforms this run only.")
        );
        assert_eq!(
            chord_off(&chord((0.0, 0.0), (2.0 * cos, 2.0 * sin)), rounding).as_deref(),
            Some("On the fitted curve, the chord is 2 degrees off level and 1 too long. Align to curve transforms this run only.")
        );
        assert_eq!(
            aligned_words(7, &chord((-4.6e-4, 0.0043), (1.0, 0.0))),
            "Run 7 aligned to its fitted curve (nose 0.00432 from (0,\u{a0}0), chord 0.246 degrees off level and 1.00047 long before)."
        );
    }

    /// Where a stored mix's curve lies, as facts: its nose by x and y, the
    /// length and the angle of its chord, the angle up or down; one that
    /// is aligned reads exactly so, whatever the map's rounding left.
    #[test]
    fn a_chord_is_said_as_facts() {
        use spline_airfoil_designer::Vec2;
        let _english = crate::i18n::ThreadLocale::new(crate::i18n::Locale::En);
        let said = |le: (f64, f64), te: (f64, f64)| {
            let facts = chord_facts(&Chord { leading: Vec2::new(le.0, le.1), trailing: Vec2::new(te.0, te.1) });
            assert!(facts.iter().all(|f| !f.alert));
            facts.map(|f| (f.label, f.value))
        };
        let named = |nose: &str, length: &str, angle: &str| [("Nose", nose), ("Chord length", length), ("Chord angle", angle)].map(|(l, v)| (l.to_string(), v.to_string()));
        assert_eq!(said((-4.6e-4, 0.0043), (1.0, 0.0)), named("x -0.00046, y 0.0043", "1.00047", "-0.246°"));
        assert_eq!(said((30.0, 8.0), (30.0, 258.0)), named("x 30, y 8", "250", "90°"));
        assert_eq!(said((3e-17, -2e-17), (1.0 - 1e-16, 1e-17)), named("x 0, y 0", "1", "0°"));
    }

    /// The words the tests name in English are the catalog's English.
    #[test]
    fn the_notice_words_are_the_catalogs() {
        let _english = crate::i18n::ThreadLocale::new(crate::i18n::Locale::En);
        assert_eq!(crate::i18n::unmarked("actions-align-menu-curve"), ALIGN_TO_CURVE);
        assert_eq!(NoticeAction::AlignToCurve.tooltip(), Some(ALIGN_TO_CURVE_TIP));
        assert_eq!(NoticeAction::Revert.tooltip(), Some(REVERT_TIP));
        assert_eq!((tf("plots-shown-aligned", &[("to", "curve".into())]).as_str(), s("plots-revert")), (SHOWN_ON_CURVE, REVERT));
        assert_eq!((report_tabs(), point_kinds()), (REPORT_TABS, POINT_KINDS));
        for (name, _) in GROUPS {
            assert_eq!(group_label(name), name);
        }
    }

    /// A search's stored (English) message is said from its structure:
    /// in English as before, in German as a German sentence; a reason the
    /// window does not know is shown as stored.
    #[test]
    fn a_searchs_reason_is_said_in_the_active_language() {
        use crate::i18n::{Locale, ThreadLocale};
        let limit = "Tolerance not reached: 11 control points are as many as the points of a section allow; the closest fit, 13, 12 control points, is farthest near x 0.012.";
        let fits = "Tolerance not reached in 200 fits; the closest fit, 13, 12 control points, is farthest near x 0.012.";
        let knots = "Tolerance not reached: the worst knot spans are as narrow as the knot spacing 0.01 allows.";
        let other = "Tolerance not reached: something new.";
        let english = ThreadLocale::new(Locale::En);
        assert_eq!(search_reason(limit).as_deref(), Some("11 control points are as many as the points of a section allow."));
        assert_eq!(search_reason(fits).as_deref(), Some("The search stopped after 200 fits."));
        assert_eq!(search_reason(knots).as_deref(), Some("The worst knot spans are as narrow as the knot spacing 0.01 allows."));
        assert_eq!(search_reason(other).as_deref(), Some("Something new."));
        assert_eq!(search_reason("Tolerance reached."), None);
        drop(english);
        let _german = ThreadLocale::new(Locale::De);
        assert_eq!(search_reason(limit).as_deref(), Some("Die Punkte eines Abschnitts lassen höchstens 11 Kontrollpunkte zu."));
        assert_eq!(search_reason(fits).as_deref(), Some("Die Suche endete nach 200 Anpassungen."));
        assert_eq!(search_reason(other).as_deref(), Some("Something new."));
    }

    /// In German the places, the offer to align and the log's sentence
    /// are whole German sentences.
    #[test]
    fn the_report_speaks_german() {
        use spline_airfoil_designer::Vec2;
        let _german = crate::i18n::ThreadLocale::new(crate::i18n::Locale::De);
        let spot = |side| Spot { x: "0.570".into(), side };
        assert_eq!((spot(Side::Lower).at(), spot(Side::Upper).near()), ("bei x 0.570, Unterseite".to_string(), "nahe x 0.570, Oberseite".to_string()));
        assert_eq!((spot(Side::Nose).at(), spot(Side::Nose).near()), ("an der Nase".to_string(), "nahe der Nase".to_string()));
        let chord = |le: (f64, f64), te: (f64, f64)| Chord { leading: Vec2::new(le.0, le.1), trailing: Vec2::new(te.0, te.1) };
        assert_eq!(
            chord_off(&chord((0.0, 0.001), (1.5, 0.001)), 5e-7).as_deref(),
            Some("Bei der angepassten Kurve liegt die Nase 0.001 von (0,\u{a0}0) entfernt und die Sehne ist 0.5 zu lang. An Kurve ausrichten transformiert nur diesen Lauf.")
        );
        assert_eq!(
            aligned_words(7, &chord((0.0, 0.0), (250.0, 0.0))),
            "Lauf 7 an seiner angepassten Kurve ausgerichtet (vorher: Nase 0 von (0,\u{a0}0) entfernt, Sehne um 0 Grad gegen die Waagerechte geneigt und 250 lang)."
        );
        assert_eq!((yes_no(true), group_label("Fairness")), ("ja", "Strakqualität"));
        let mix_of = |n: usize| mix_words("9", &vec![spline_airfoil_designer::project::MixSource { run: None, name: "a".into(), weight: 0.1, locked: false }; n]);
        assert!(mix_of(6).ends_with(" und 1 weiteres.") && mix_of(7).ends_with(" und 2 weitere."), "{} {}", mix_of(6), mix_of(7));
    }
}
