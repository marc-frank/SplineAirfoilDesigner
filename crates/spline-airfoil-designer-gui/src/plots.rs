//! The plots: the airfoil with its fit and overlays, convergence, the
//! comparison of runs, and the thickness and camber of a report.
//!
//! A plot is a framed canvas with axes on the left and bottom, drawn as the
//! Python version drew them (see `axes`); egui_plot supplies the transform
//! and panning. Every item is painted through the transform, so lines
//! break at gaps, markers have the Logbook shapes and items stack in drawing
//! order. Log axes plot `log10` of the values with decade labels. The
//! wheel zooms about the cursor in a short glide.

use eframe::egui::{self, Color32, Pos2, Rangef, Rect, Response, Stroke, Ui, Vec2 as EVec2};
use egui_plot::{Plot, PlotBounds, PlotPoint, PlotTransform};
use spline_airfoil_designer::analysis::{foot_points, jump_text, resolved_deviation, FootPoints};
use spline_airfoil_designer::geometry::{Chord, ChordFrame};
use spline_airfoil_designer::bspline_varpro::airfoil::outline_size;
use spline_airfoil_designer::bspline_varpro::basis::{distinct, linspace};
use spline_airfoil_designer::bspline_varpro::curve::right_normal;
use spline_airfoil_designer::bspline_varpro::diagnostics::CurvatureProfile;
use spline_airfoil_designer::{BSpline, Vec2};

use crate::axes;
use crate::overlays::{comb_teeth, deviation, orientation, tolerance_line, CombTeeth, Deviation, Outline, Quantity, Strokes, Tooth, INSIDE, OUTSIDE};
pub use crate::overlays::CombLaw;
use spline_airfoil_designer::formatting::{fixed, number};
use crate::theme::{nearest_on_segment, size, typeface, Glyph, Line, Palette};

/// What + and - on the profile zoom by, in notches of the wheel: a press,
/// and each repeat of the key held, some thirty a second.
const KEY_NOTCHES: f64 = 3.0;
pub const REPEAT_NOTCHES: f64 = 0.25;

/// A running zoom glide.
struct Glide {
    axis: crate::motion::GlideAxis,
    center: PlotPoint,
}

impl Glide {
    /// A zoom by `notches` of the wheel about `center`, added to what is
    /// left of the one that runs.
    fn push(glide: &mut Option<Glide>, notches: f64, center: PlotPoint) {
        let g = glide.get_or_insert_with(|| Glide { axis: Default::default(), center });
        g.axis.push(crate::widgets::wheel_log_zoom(notches));
        g.center = center;
    }
}

/// A way from one range to another.
struct Way {
    from: PlotBounds,
    to: PlotBounds,
    start: Option<f64>,
}

impl Way {
    /// The range `t` of the way: its width grows or shrinks at an even rate,
    /// about the point that both ranges show in one place.
    fn at(&self, t: f32) -> PlotBounds {
        let t = f64::from(t);
        let ends = [0, 1].map(|k| {
            let [(a0, a1), (b0, b1)] = [&self.from, &self.to].map(|b| (b.min()[k], b.max()[k]));
            let (a, b) = (a1 - a0, b1 - b0);
            let ratio = b / a;
            let t = if ratio.is_finite() && ratio > 0.0 && (ratio - 1.0).abs() > 1e-6 { (ratio.powf(t) - 1.0) / (ratio - 1.0) } else { t };
            (a0 + (b0 - a0) * t, a1 + (b1 - a1) * t)
        });
        PlotBounds::from_min_max([ends[0].0, ends[1].0], [ends[0].1, ends[1].1])
    }
}

/// View state of one plot: the zoom glide, a pending range, whether it
/// follows its data and the space its axes keep for tick labels.
pub struct View {
    glide: Option<Glide>,
    /// Data bounds to show on the next frame, padded for the plot's size.
    pending: Option<PlotBounds>,
    /// Bounds to show on the next frame as they are (a view put back, or
    /// zoomed to a place).
    exact: Option<PlotBounds>,
    /// The next range is one asked for: the view moves there from where it
    /// is, `way`, until it arrives or the user zooms or pans.
    asked: bool,
    way: Option<Way>,
    /// Fit the range to the data when it changes, until the user zooms or pans.
    pub follow: bool,
    /// The data bounds last fitted: what autoscale shows again.
    home: Option<PlotBounds>,
    /// Where the autoscale button was last drawn.
    #[cfg(test)]
    pub autoscale_at: Option<egui::Pos2>,
    /// The range the plot showed on the last frame.
    #[cfg(test)]
    pub shown: Option<PlotBounds>,
    /// Width of the left axis's labels and height of the bottom axis's.
    left_text: f32,
    bottom_text: f32,
    /// The profile's left gutter: as wide as its y labels need, the
    /// theme's at the least.
    gutter_left: f32,
    /// The plot sits in a page that scrolls (the report's charts): the
    /// wheel scrolls the page, and zooms the plot only with Ctrl (Cmd).
    pub in_page: bool,
    /// The profile: an automatic range keeps the data below this screen
    /// height (a notice floating over the frame's top).
    pub clear_below: Option<f32>,
    /// The size of the plot on the last frame drawn, its axes with it.
    outer: EVec2,
    /// The size of the frame on the last frame drawn, and the points at its
    /// top kept clear for the notice.
    frame: EVec2,
    clear_top: f32,
    /// The profile: the points on each side of the data (left, right, below,
    /// above) its comb takes, and the settings the comb is drawn with; none
    /// while it is off ([`MainPlot::comb_room`]).
    comb: Option<CombSettings>,
    comb_room: [f32; 4],
    /// The same as the last automatic range kept clear.
    comb_kept: (Option<CombSettings>, [f32; 4]),
    /// The user zoomed or panned since the range was last fitted: the view
    /// is the user's.
    moved: bool,
    /// Shift-drag draws a box rather than panning (the runs chart).
    pub box_select: bool,
    /// A box is being drawn (it goes on if Shift is let go): no pan.
    pub boxing: bool,
    /// The zoom readout beside the autoscale icon, as last drawn.
    #[cfg(test)]
    pub zoom_readout: Option<String>,
    /// Points at the frame's bottom an automatic range keeps clear of the
    /// data (the sweep plan's baseline).
    pub clear_bottom: f32,
    /// Where a framed chart drew its parts, as last drawn.
    #[cfg(test)]
    pub drawn: ChartDrawn,
}

/// Where a framed chart (not the profile) drew its parts, on screen.
#[cfg(test)]
#[derive(Debug, Clone, Default)]
pub struct ChartDrawn {
    /// The chart and its plot area.
    pub outer: Option<Rect>,
    pub frame: Option<Rect>,
    /// The turned y title's box.
    pub y_title: Option<Rect>,
    /// The tick labels' boxes, as Qt measures them (0.8 of the line).
    pub y_labels: Vec<Rect>,
    pub x_labels: Vec<Rect>,
    /// The key's entries: a sample and its name each.
    pub key: Vec<Rect>,
}

impl Default for View {
    fn default() -> Self {
        View {
            glide: None,
            pending: None,
            exact: None,
            asked: false,
            way: None,
            follow: true,
            home: None,
            #[cfg(test)]
            autoscale_at: None,
            #[cfg(test)]
            shown: None,
            left_text: 30.0,
            bottom_text: 18.0,
            gutter_left: size::PROFILE_GUTTER[0],
            in_page: false,
            clear_below: None,
            outer: EVec2::ZERO,
            frame: EVec2::ZERO,
            clear_top: 0.0,
            comb: None,
            comb_room: [0.0; 4],
            comb_kept: (None, [0.0; 4]),
            moved: false,
            box_select: false,
            boxing: false,
            #[cfg(test)]
            zoom_readout: None,
            clear_bottom: 0.0,
            #[cfg(test)]
            drawn: ChartDrawn::default(),
        }
    }
}

impl View {
    /// Back to following its data; the axes keep the room their labels
    /// took (pyqtgraph's axes outlive a cleared plot).
    pub fn reset(&mut self) {
        *self = View {
            left_text: self.left_text,
            bottom_text: self.bottom_text,
            gutter_left: self.gutter_left,
            in_page: self.in_page,
            clear_below: self.clear_below,
            box_select: self.box_select,
            clear_bottom: self.clear_bottom,
            ..View::default()
        };
    }

    /// Shows `bounds` (padded as an automatic range) on the next frame.
    pub fn fit(&mut self, bounds: Option<PlotBounds>) {
        if let Some(b) = bounds {
            self.pending = Some(b);
            self.home = Some(b);
        }
        self.exact = None;
        self.glide = None;
        self.moved = false;
    }

    /// Whether the view is fitted to its data on the next frame.
    #[cfg(test)]
    pub fn fits_next(&self) -> bool {
        self.pending.is_some()
    }

    /// Other data, with the view held where it is: autoscale shows `bounds`.
    pub fn hold(&mut self, bounds: Option<PlotBounds>) {
        self.home = bounds.or(self.home);
        self.pending = None;
        self.follow = false;
        self.glide = None;
    }

    /// Shows `part` (padded as an automatic range) of data within `all` on
    /// the next frame, as asked for: the view is the user's.
    pub fn show_part(&mut self, part: PlotBounds, all: Option<PlotBounds>) {
        self.hold(all);
        self.pending = Some(part);
        self.asked = true;
        self.moved = true;
    }

    /// Whether the view, `shown` when last drawn, stays for other data
    /// within `b`: of about the size of those before, and in a view the user
    /// zoomed or panned in part, else whole and under the notice's band. A
    /// view whose fit is not drawn yet is of data that were never on screen:
    /// it does not stay.
    fn stays_for(&self, shown: Option<PlotBounds>, b: &PlotBounds) -> bool {
        let undrawn = self.follow && self.pending.is_some();
        let band = f64::from(self.clear_top / self.frame.y.max(1.0));
        let in_view = |v: PlotBounds| if self.moved { overlap(&v, b) } else { holds(&v, b) && b.max()[1] <= v.max()[1] - band * v.height() };
        !undrawn && self.home.is_none_or(|home| alike(&home, b)) && shown.is_none_or(in_view)
    }

    /// The range that shows data within `b` whole in a frame of `size`:
    /// padded, clear of what is drawn over the frame's edges, and with
    /// equal scales of the frame's shape.
    fn automatic(&self, b: &PlotBounds, axes: &Axes, size: EVec2) -> PlotBounds {
        // An automatic range is padded by 1/sqrt(pixels) of its width, 2 to 10 %.
        // The markers' pixels widen the range first, as in pyqtgraph.
        let pad = axes.marker_pad as f64;
        let range = |lo: f64, hi: f64, pixels: f32, below: f32, above: f32| {
            if axes.profile {
                // The data with a fixed margin of points round it, and the
                // room kept clear on either side of it.
                let margin = f64::from(size::AUTOSCALE_MARGIN);
                let (below, above) = (margin + f64::from(below), margin + f64::from(above));
                let inner = (f64::from(pixels) - below - above).max(1.0);
                if hi <= lo {
                    return axes::padded(lo, hi, 0.0);
                }
                let per_point = (hi - lo) / inner;
                return (lo - per_point * below, hi + per_point * above);
            }
            let px = if hi > lo { (hi - lo) / pixels.max(1.0) as f64 } else { 0.0 };
            axes::padded(lo - (pad + f64::from(below)) * px, hi + pad * px, axes::auto_padding(pixels as f64))
        };
        let [left, right, under, over] = self.comb_room;
        let (mut x0, mut x1) = range(b.min()[0], b.max()[0], size.x, left, right);
        let (mut y0, mut y1) = range(b.min()[1], b.max()[1], size.y, under + self.clear_bottom, over + self.clear_top);
        // With equal scales the range has the frame's shape. The axis with
        // room to spare is widened to it here; left to the plot, the height
        // is cut to the width about its middle, and what was asked for at
        // the top and bottom (the point a zoom is on) is out of view.
        if axes.equal_aspect && size.x > 0.0 && size.y > 0.0 && x1 > x0 && y1 > y0 {
            let shape = (size.x / size.y) as f64;
            let (width, height) = (x1 - x0, y1 - y0);
            if width < height * shape {
                let middle = (x0 + x1) / 2.0;
                (x0, x1) = (middle - height * shape / 2.0, middle + height * shape / 2.0);
            } else {
                let middle = (y0 + y1) / 2.0;
                (y0, y1) = (middle - width / shape / 2.0, middle + width / shape / 2.0);
            }
        }
        PlotBounds::from_min_max([x0, y0], [x1, y1])
    }

    /// The width autoscale gives the view in the frame last drawn: how far
    /// the view is zoomed is told against it. None before that.
    fn autoscaled_width(&self, axes: &Axes) -> Option<f64> {
        self.home.filter(|_| self.frame.x > 0.0).map(|b| self.automatic(&b, axes, self.frame).width()).filter(|w| w.is_finite() && *w > 0.0)
    }

    /// Autoscale (pyqtgraph's "A" button, or a double-click): the data in
    /// view again, and followed as it changes.
    pub fn autoscale(&mut self) {
        self.follow = true;
        self.moved = false;
        self.exact = None;
        self.glide = None;
        self.asked = true;
        if let Some(b) = self.home {
            self.pending = Some(b);
        }
    }

    /// The range it shows, `shown` when last drawn: where it goes, while it
    /// is on its way.
    fn arrives_at(&self, shown: Option<PlotBounds>) -> Option<PlotBounds> {
        self.way.as_ref().map(|w| w.to).or(shown)
    }
}

/// Bounds of points (in plot coordinates), skipping non-finite ones.
pub fn bounds_of(points: impl IntoIterator<Item = [f64; 2]>) -> Option<PlotBounds> {
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for p in points {
        if p[0].is_finite() && p[1].is_finite() {
            for k in 0..2 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
    }
    (min[0] <= max[0]).then(|| PlotBounds::from_min_max(min, max))
}

/// Axis setup of a plot.
pub struct Axes<'a> {
    pub x_label: &'a str,
    pub y_label: &'a str,
    pub log_x: bool,
    pub log_y: bool,
    /// Text labels at positions of the x axis (a categorical axis).
    pub x_ticks: Option<&'a [(f64, String)]>,
    /// The x values are whole numbers: no ticks between them.
    pub whole_x: bool,
    /// The same of the y axis.
    pub y_ticks: Option<&'a [(f64, String)]>,
    pub whole_y: bool,
    pub equal_aspect: bool,
    /// Pixels an automatic range keeps around the data for its largest
    /// marker (0.7072 of its outer width, as pyqtgraph pads a scatter).
    pub marker_pad: f32,
    /// The profile's frame (design language, Plot items): the sheet itself with
    /// no box, fixed gutters, one level of ticks pointing out with a label
    /// each, the axis titles written level in the left gutter, and 16 points
    /// round the data when it autoscales.
    pub profile: bool,
    /// The key of a framed chart: it stands in the band above the plot
    /// area, so it never covers the data.
    pub key: &'a [KeyEntry<'a>],
}

/// One entry of a chart's key: a sample of its line and its name.
#[derive(Clone, Copy)]
pub struct KeyEntry<'a> {
    pub name: &'a str,
    pub stroke: Stroke,
    pub pattern: Line,
}

/// The key's rows, each its entries (index and width) laid out from the
/// left, every row as wide as `room` at the most (an entry wider than that
/// stands alone in its row).
fn key_rows(key: &[KeyEntry], room: f32, measure: impl Fn(&str) -> f32) -> Vec<Vec<(usize, f32)>> {
    let mut rows: Vec<Vec<(usize, f32)>> = Vec::new();
    let mut used = 0.0;
    for (i, entry) in key.iter().enumerate() {
        let width = size::KEY_SAMPLE + size::LABEL_GAP + measure(entry.name);
        match rows.last_mut() {
            Some(row) if used + size::WIDE_GAP + width <= room => {
                row.push((i, width));
                used += size::WIDE_GAP + width;
            }
            _ => {
                rows.push(vec![(i, width)]);
                used = width;
            }
        }
    }
    rows
}

/// The room a framed chart `width` wide gives a row of its key: from its
/// left axis margin to its plot area's right edge.
fn key_room(width: f32) -> f32 {
    width - 2.0 * FRAME_INSET - AXIS_MARGIN - PLOT_MARGIN
}

/// The band above a framed chart's plot area: the plot margin for its key,
/// and a line more for each row of it past the first; without a key what the
/// half of a tick label at the plot area's top needs.
fn top_band(rows: usize) -> f32 {
    match rows {
        0 => AXIS_MARGIN,
        _ => PLOT_MARGIN + (rows - 1) as f32 * typeface::BASE_LINE,
    }
}

/// The key's names: Base pencil.
fn key_font() -> egui::FontId {
    egui::FontId::proportional(typeface::BASE)
}

/// The least height of a framed chart `width` wide: what `show_plot` keeps
/// round the plot area (the insets, the band above it with the key, the
/// tick labels and the x title under it) and a plot area that holds the
/// turned y title whole and three major ticks at their least spacing.
pub fn chart_height(ui: &Ui, view: &View, axes: &Axes, width: f32) -> f32 {
    let rows = key_rows(axes.key, key_room(width), |s| crate::fonts::layout_width(ui, s, &key_font())).len();
    let around = 2.0 * FRAME_INSET + top_band(rows) + AXIS_MARGIN + view.bottom_text + TICK_OFFSET[1] + LABEL_EXTENT;
    let title = if axes.y_label.is_empty() { 0.0 } else { crate::fonts::layout_width(ui, axes.y_label, &egui::FontId::proportional(typeface::BASE)) };
    (around + title.max(2.0 * size::PROFILE_TICK_MIN)).ceil()
}

/// The pixel padding of a marker `side` pixels wide with a `pen` outline.
pub fn marker_pad(side: f32, pen: f32) -> f32 {
    0.7072 * (side + pen)
}

/// Space between the plot frame and the plot item (half the 3 px outline
/// of an export, rounded up, inside the 1 px border).
const FRAME_INSET: f32 = 3.0;
/// The plot item's margins: small at the axes, wide on the right and above
/// with a key there.
const AXIS_MARGIN: f32 = size::CONTROL_GAP;
const PLOT_MARGIN: f32 = 24.0;
/// What an axis label adds to its axis (0.8 of the label's 24 px box).
const LABEL_EXTENT: f32 = 19.2;
/// Gap between the axis line and its tick labels: left, bottom.
const TICK_OFFSET: [f32; 2] = [5.0, 2.0];
/// Tick labels a point below the base size; axis labels at the base size.
const TICK_FONT: f32 = typeface::MICRO;

/// Ticks of one axis, per level: screen positions and labels (`None`: not drawn).
struct AxisTicks {
    levels: Vec<Vec<(f32, Option<String>)>>,
}

/// The least room between two labels of a categorical axis.
const LABEL_GAP: f32 = 6.0;

/// Where an axis puts its ticks.
enum TickSource<'a> {
    /// At these positions, with these labels.
    Labels(&'a [(f64, String)]),
    /// Chosen for the range; `whole` keeps only whole numbers.
    Auto { whole: bool },
}

/// Whether a tick label `extent` long centred at `at` along its axis keeps
/// within `room`.
fn fits_along(room: Rangef, at: f32, extent: f32) -> bool {
    at - extent / 2.0 >= room.min - 0.5 && at + extent / 2.0 <= room.max + 0.5
}

/// The ticks of an axis showing `range` on `length` pixels, whose labels
/// have the `room` along it, or the given labels of a categorical axis.
fn axis_ticks(
    range: (f64, f64),
    length: f32,
    log: bool,
    source: TickSource,
    to_screen: impl Fn(f64) -> f32,
    measure: impl Fn(&str) -> f32,
    room: Rangef,
) -> AxisTicks {
    let fits = |at: f32, extent: f32| fits_along(room, at, extent);
    let levels: Vec<(Vec<f64>, Vec<String>)> = match source {
        // The labels of a categorical axis: of those in view, from the
        // first on, each that keeps clear of the one before it (thousands of
        // categories have room for a few labels). A category without a
        // label has no tick either.
        TickSource::Labels(given) => {
            let (a, b) = (to_screen(range.0), to_screen(range.1));
            let (low, high) = (a.min(b) - 0.5, a.max(b) + 0.5);
            let mut in_view: Vec<(f32, &(f64, String))> = given.iter().map(|g| (to_screen(g.0), g)).filter(|(at, _)| (low..=high).contains(at)).collect();
            in_view.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut kept: Vec<&(f64, String)> = Vec::new();
            let mut taken = axes::Taken::new(LABEL_GAP);
            for (at, label) in in_view {
                // Measured only where it can stand at all.
                if !taken.clear(at, at) {
                    continue;
                }
                let half = measure(&label.1) / 2.0;
                if taken.place(at - half, at + half) {
                    kept.push(label);
                }
            }
            return AxisTicks { levels: vec![kept.into_iter().map(|(v, s)| (to_screen(*v), Some(s.clone()))).collect()] };
        }
        TickSource::Auto { whole } => {
            let levels = axes::tick_values(range.0, range.1, length as f64, log);
            let levels = if whole && !log { axes::whole_number_levels(levels, range.0, range.1) } else { levels };
            let strings = if log { axes::log_labels(&levels, |v, label| fits(to_screen(v), measure(label))) } else { axes::linear_labels(&levels) };
            levels.into_iter().map(|l| l.values).zip(strings).collect()
        }
    };
    let (a, b) = (to_screen(range.0), to_screen(range.1));
    let (low, high) = (a.min(b), a.max(b));
    let positioned: Vec<Vec<(f32, String)>> = levels
        .iter()
        .map(|(values, strings)| {
            values
                .iter()
                .zip(strings)
                .map(|(&v, s)| (to_screen(v), s.clone()))
                .filter(|(x, _)| *x >= low - 0.5 && *x <= high + 0.5)
                .collect()
        })
        .collect();
    let extents: Vec<Vec<(f32, bool)>> = positioned
        .iter()
        .map(|l| {
            l.iter()
                .filter(|(_, s)| !s.is_empty())
                .map(|(x, s)| {
                    let e = measure(s);
                    (e, fits(*x, e))
                })
                .collect()
        })
        .collect();
    let labelled = axes::labelled_levels(&extents, length);
    AxisTicks {
        levels: positioned
            .into_iter()
            .enumerate()
            .map(|(i, l)| l.into_iter().map(|(x, s)| (x, (i < labelled && !s.is_empty()).then_some(s))).collect())
            .collect(),
    }
}

/// The tick labels of one axis of a framed chart: of the `upright` one left
/// of the frame, right-aligned, else centred under it. One that does not fit
/// in the `room` along its axis, or would overlap one already drawn on the axis, is left
/// out: the levels come major first, so a major label never gives way.
/// Returns how far they reach across the axis (the widest or the tallest)
/// and the box of each.
fn paint_tick_labels(painter: &egui::Painter, p: &Palette, frame: Rect, (ticks, room): (&AxisTicks, Rangef), upright: bool, font: &egui::FontId, measure: impl Fn(&str) -> EVec2) -> (f32, Vec<Rect>) {
    let mut taken = axes::Taken::new(0.0);
    let (mut across, mut drawn) = (0.0f32, Vec::new());
    for (at, text) in ticks.levels.iter().flatten() {
        let Some(text) = text else { continue };
        let galley = painter.layout_no_wrap(text.clone(), font.clone(), p.pencil);
        let size = galley.size();
        let half = if upright { (size.y * 0.8).ceil() / 2.0 } else { size.x / 2.0 };
        if !fits_along(room, *at, 2.0 * half) || !taken.place(at - half, at + half) {
            continue;
        }
        let (corner, extent) = if upright {
            // As wide as Qt lays the label out, right-aligned at the offset.
            let width = measure(text).x;
            (egui::pos2(frame.left() - TICK_OFFSET[0] - width, at - half), EVec2::new(width, 2.0 * half))
        } else {
            (egui::pos2(at - half, frame.bottom() + TICK_OFFSET[1] + 0.5), EVec2::new(size.x, size.y * 0.8))
        };
        across = across.max(if upright { extent.x } else { extent.y });
        drawn.push(Rect::from_min_size(corner, extent));
        let top = if upright { at - size.y / 2.0 } else { corner.y };
        painter.galley(egui::pos2(corner.x, top), galley, p.pencil);
    }
    (across, drawn)
}

/// Where the autoscale button sits: 4 px in from the frame's lower left.
fn autoscale_rect(frame: Rect) -> Rect {
    let side = size::CONTROL_HEIGHT - 4.0;
    Rect::from_min_size(egui::pos2(frame.left() + 4.0, frame.bottom() - 4.0 - side), EVec2::splat(side))
}

/// The autoscale button's look, in the lower left corner of `frame`.
fn paint_autoscale(ui: &Ui, p: &Palette, frame: Rect, response: &Response) {
    let rect = autoscale_rect(frame);
    let radius = egui::CornerRadius::same(size::CONTROL_RADIUS);
    let fill = if response.hovered() { p.raised } else { p.field };
    ui.painter().rect_filled(rect, radius, fill);
    let border = if response.has_focus() { p.focus(fill) } else if response.hovered() { p.edge } else { p.rule };
    ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, border), egui::StrokeKind::Inside);
    Glyph::Autoscale.paint(ui.painter(), rect.center(), size::GLYPH, if response.hovered() { p.ink } else { p.pencil });
}

/// The zoom readout for a view `factor` times narrower than its
/// autoscaled span: "Zoomed 20 times", "Zoomed 1.4 times", "Zoomed out 3
/// times"; "Zoomed" where the times would read 1, and none at the
/// autoscaled size (a pan only).
pub fn zoom_words(factor: f64) -> Option<String> {
    if !factor.is_finite() || factor <= 0.0 {
        return None;
    }
    let (id, r) = if factor >= 1.0 { ("plots-zoomed-in", factor) } else { ("plots-zoomed-out", 1.0 / factor) };
    // The smallest turn of a wheel changes the scale by less than a tenth
    // of a percent, a pan by its rounding alone.
    if number(r, ".5g") == "1" {
        return None;
    }
    let times = times_text(r);
    Some(if times == "1" { crate::i18n::t("plots-zoomed") } else { crate::i18n::tf(id, &[("times", times.into())]) })
}

/// How many times one size is another, for a readout: two figures, and
/// whole numbers from 10 on.
pub(crate) fn times_text(ratio: f64) -> String {
    if ratio >= 10.0 { format!("{ratio:.0}") } else { number(ratio, ".2g") }
}

/// The profile's frame in `outer`: its gutters off (design language, Plot
/// items), the left one `left` wide (as its y labels need,
/// [`MainPlot::left_gutter`]).
pub fn profile_frame(outer: Rect, left: f32) -> Rect {
    let [_, right, bottom, top] = size::PROFILE_GUTTER;
    Rect::from_min_max(outer.min + EVec2::new(left, top), outer.max - EVec2::new(right, bottom))
}

/// How far down from the top of the profile's `frame` a floating notice may
/// reach, the gap under it included: the other half is the airfoil's, which
/// is fitted below the notice.
pub fn notice_room(frame: Rect) -> f32 {
    frame.height() / 2.0
}

/// Shows a framed plot and returns its response; `paint` draws the items.
pub fn show_plot(
    ui: &mut Ui,
    p: &Palette,
    id: &str,
    view: &mut View,
    axes: &Axes,
    motion_ms: u64,
    paint: impl FnOnce(&Canvas),
) -> Response {
    let outer = ui.available_rect_before_wrap();
    let radius = crate::widgets::menu_radius();
    ui.painter().rect_filled(outer, radius, p.sheet);
    let item = outer.shrink(FRAME_INSET);
    // The key's rows, in the band above the plot area.
    let key_font = key_font();
    let key = if axes.profile { vec![] } else { key_rows(axes.key, key_room(outer.width()), |s| crate::fonts::layout_width(ui, s, &key_font)) };
    let frame = if axes.profile {
        profile_frame(outer, view.gutter_left)
    } else {
        ui.painter().rect_stroke(outer, radius, Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
        let left = item.left() + AXIS_MARGIN + view.left_text + TICK_OFFSET[0] + LABEL_EXTENT;
        let bottom = item.bottom() - AXIS_MARGIN - (view.bottom_text + TICK_OFFSET[1] + LABEL_EXTENT);
        Rect::from_min_max(egui::pos2(left, item.top() + top_band(key.len())), egui::pos2(item.right() - PLOT_MARGIN, bottom))
    };
    let frame = if frame.width() > 1.0 && frame.height() > 1.0 { frame } else { Rect::from_min_size(item.min, EVec2::splat(2.0)) };

    let log_x = axes.log_x;
    let log_y = axes.log_y;
    let mut plot = Plot::new(id)
        .show_axes(false)
        .show_grid(false)
        .show_x(false)
        .show_y(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_double_click_reset(false)
        .show_background(false)
        .auto_bounds(false)
        // The frame above is what the axes leave, however little: egui_plot
        // would take 64 points and draw over them.
        .min_size(EVec2::ZERO)
        // An empty plot shows 0 to 1 on both axes, as pyqtgraph's.
        .default_x_bounds(0.0, 1.0)
        .default_y_bounds(0.0, 1.0);
    if axes.equal_aspect {
        plot = plot.data_aspect(1.0);
    }
    // The keys work the profile alone: a framed chart is no Tab stop.
    if !axes.profile {
        plot = plot.sense(egui::Sense::CLICK | egui::Sense::DRAG);
    }
    // Shift-drag is a box select where the plot has one: no panning then,
    // and the drag is not the user's move of the view.
    let boxing = view.box_select && (view.boxing || ui.input(|i| i.modifiers.shift));
    let touch = crate::widgets::touch_gesture(ui, frame);
    if boxing || touch.is_some() {
        plot = plot.allow_drag(false);
    }
    let profile = axes.profile;
    // A notice floating over the profile's top: the automatic range keeps
    // its band clear. Every view the user has not zoomed or panned fits its
    // data again when the band or the frame's size changes; a view the user
    // moved is theirs, and its autoscale keeps the band clear.
    let clear_top = if profile { view.clear_below.map_or(0.0, |y| (y - frame.top()).max(0.0).round()) } else { 0.0 };
    // A plot of another size shows its range at once: it is being dragged.
    // (Its frame alone changes with the axis labels, also on the way.)
    let resized = std::mem::replace(&mut view.outer, outer.size()) != outer.size();
    if (frame.size(), clear_top) != (view.frame, view.clear_top) {
        (view.frame, view.clear_top) = (frame.size(), clear_top);
        if !view.moved && view.home.is_some() {
            view.autoscale();
        }
    }
    // The profile's comb: a view that follows its data is fitted again when
    // the comb is switched on or off or drawn another way, and when its
    // teeth need more room than was kept. Room they no longer need stays
    // until then, so that the view does not move at each step of a running
    // fit.
    let grown = view.comb_room.iter().zip(view.comb_kept.1).any(|(need, kept)| *need >= kept + 1.0);
    if view.follow && (view.comb != view.comb_kept.0 || grown) {
        view.pending = view.pending.or(view.home);
        view.asked = true;
    }
    if view.pending.is_some() {
        view.comb_kept = (view.comb, view.comb_room);
    }
    let exact = view.exact.take();
    let pending = view.pending.take().map(|b| view.automatic(&b, axes, frame.size()));
    let pending = exact.or(pending);
    let in_page = view.in_page;
    let (glide, way) = (&mut view.glide, &mut view.way);
    let asked = std::mem::take(&mut view.asked);
    let mut user_moved = false;
    let mut autoscale_key = false;
    let response = ui
        .scope_builder(egui::UiBuilder::new().max_rect(frame), |ui| {
            plot.show(ui, |plot_ui| {
                match (pending, way.as_mut()) {
                    (Some(to), _) if asked && !resized => *way = Some(Way { from: plot_ui.plot_bounds(), to, start: None }),
                    (Some(to), Some(w)) => w.to = to,
                    (Some(b), None) => plot_ui.set_plot_bounds(b),
                    (None, _) => {}
                }
                if let Some(w) = way {
                    let t = if resized { 1.0 } else { crate::motion::on_plot(plot_ui.ctx(), &mut w.start) };
                    plot_ui.set_plot_bounds(if t < 1.0 { w.at(t) } else { w.to });
                    if t >= 1.0 {
                        *way = None;
                    }
                }
                let response = plot_ui.response().clone();
                let bounds = plot_ui.plot_bounds();
                let middle = PlotPoint::new((bounds.min()[0] + bounds.max()[0]) / 2.0, (bounds.min()[1] + bounds.max()[1]) / 2.0);
                if response.dragged_by(egui::PointerButton::Primary) && !boxing {
                    *glide = None;
                    user_moved = true;
                }
                if response.double_clicked() {
                    user_moved = false;
                }
                // The profile's keys while it has the focus (a click in it,
                // or F6): arrows pan, + and - zoom about the centre, 0
                // autoscales.
                if profile && response.clicked() {
                    response.request_focus();
                }
                if profile && response.has_focus() {
                    let ctx = plot_ui.ctx().clone();
                    // The arrows are the profile's, not a move of the focus.
                    let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
                    ctx.memory_mut(|m| m.set_focus_lock_filter(response.id, arrows));
                    let key = |k: egui::Key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
                    // A step of 48 points, in plot units (the bounds move).
                    let pan = (f64::from(size::PROFILE_TICK_MIN) / plot_ui.transform().dpos_dvalue_x().abs().max(f64::MIN_POSITIVE)) as f32;
                    let mut delta = EVec2::ZERO;
                    for (k, d) in [
                        (egui::Key::ArrowLeft, EVec2::new(-pan, 0.0)),
                        (egui::Key::ArrowRight, EVec2::new(pan, 0.0)),
                        (egui::Key::ArrowUp, EVec2::new(0.0, pan)),
                        (egui::Key::ArrowDown, EVec2::new(0.0, -pan)),
                    ] {
                        if key(k) {
                            delta += d;
                        }
                    }
                    if delta != EVec2::ZERO {
                        plot_ui.translate_bounds(delta);
                        *glide = None;
                        user_moved = true;
                    }
                    let mut notches = 0.0;
                    ctx.input_mut(|i| {
                        i.events.retain(|e| {
                            let egui::Event::Key { key, pressed: true, repeat, modifiers, .. } = e else { return true };
                            let way = match key {
                                egui::Key::Plus | egui::Key::Equals => 1.0,
                                egui::Key::Minus => -1.0,
                                _ => return true,
                            };
                            let zooms = modifiers.matches_logically(egui::Modifiers::NONE);
                            if zooms {
                                notches += way * if *repeat { REPEAT_NOTCHES } else { KEY_NOTCHES };
                            }
                            !zooms
                        });
                    });
                    if notches != 0.0 {
                        Glide::push(glide, notches, middle);
                        user_moved = true;
                    }
                    autoscale_key = key(egui::Key::Num0);
                }
                // Wheel: glide the zoom about the cursor (in a page that
                // scrolls, only with Ctrl: the plain wheel is the page's).
                let zooms = !in_page || plot_ui.ctx().input(|i| i.modifiers.command);
                if response.hovered() && zooms {
                    let notches = crate::widgets::wheel_notches(plot_ui.ctx());
                    if notches != 0.0 {
                        Glide::push(glide, notches, plot_ui.pointer_coordinate().unwrap_or(middle));
                        if !in_page {
                            crate::motion::cancel_scroll(plot_ui.ctx(), true);
                        }
                        user_moved = true;
                    }
                }
                if let Some((at, factor)) = crate::widgets::pinch(&response, touch) {
                    *glide = None;
                    let center = plot_ui.transform().value_from_position(at);
                    plot_ui.zoom_bounds(EVec2::splat(factor), center);
                    user_moved = true;
                }
                if let Some(g) = glide {
                    let dlog = g.axis.step_ctx(plot_ui.ctx(), motion_ms, crate::motion::ZOOM_SETTLE);
                    if dlog != 0.0 {
                        plot_ui.zoom_bounds(EVec2::splat(dlog.exp() as f32), g.center);
                    }
                    if !g.axis.active() {
                        *glide = None;
                    }
                }
                // A thumb wheel pans like a horizontal drag. Keep the point
                // under the cursor anchored through a simultaneous zoom.
                if response.hovered() && !in_page && !boxing && touch.is_none() {
                    let dx = crate::widgets::wheel_pan(plot_ui.ctx());
                    if dx != 0.0 {
                        let shift = -f64::from(dx) / plot_ui.transform().dpos_dvalue_x();
                        plot_ui.translate_bounds(EVec2::new(shift as f32, 0.0));
                        if let Some(g) = glide {
                            g.center.x += shift;
                        }
                        user_moved = true;
                    }
                }
            })
        })
        .inner;
    response.response.widget_info(|| {
        let name = match axes.profile {
            true => crate::i18n::t("tab-profile"),
            false => crate::i18n::tf("plots-chart-name", &[("y", axes.y_label.into()), ("x", axes.x_label.into())]),
        };
        egui::WidgetInfo::labeled(egui::Role::Image, true, name)
    });
    ui.allocate_rect(outer, egui::Sense::hover());
    if user_moved {
        view.follow = false;
        view.moved = true;
        view.way = None;
    }
    if response.response.double_clicked() || autoscale_key {
        view.autoscale();
        ui.ctx().request_repaint();
    }
    let transform = response.transform;
    let frame = *transform.frame();
    // Zoomed or panned: the autoscale button in the plot's lower left
    // corner, as pyqtgraph's "A".
    #[cfg(test)]
    {
        view.autoscale_at = (!view.follow).then(|| autoscale_rect(frame).center());
    }
    let bounds = *transform.bounds();
    // Beside it, how far the view is zoomed against its autoscaled span.
    let readout = view.autoscaled_width(axes).filter(|_| !view.follow).and_then(|width| zoom_words(width / bounds.width()));
    #[cfg(test)]
    {
        view.zoom_readout = readout.clone();
    }
    // Both take their place and the click now and are drawn over the grid
    // and the marks, which come after.
    let button = (!view.follow).then(|| {
        let response = ui.interact(autoscale_rect(frame), ui.make_persistent_id((id, "autoscale")), egui::Sense::click());
        // With the keys, Enter presses it, not a dialog's default button.
        crate::widgets::answers_enter(ui, &response);
        let tip = crate::i18n::s("plot-autoscale-tip");
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
        if response.clicked() {
            view.autoscale();
            ui.ctx().request_repaint();
        }
        response
    });
    let readout = readout.filter(|_| !view.follow).map(|text| {
        let galley = ui.painter().layout_no_wrap(text, egui::FontId::proportional(typeface::MICRO), p.pencil);
        let icon = autoscale_rect(frame);
        let at = egui::pos2(icon.right() + size::ZOOM_READOUT_GAP - size::HALO, icon.center().y - galley.size().y / 2.0);
        (Rect::from_min_size(at, crate::widgets::halo_size(&galley)), galley)
    });
    let corner = button.iter().map(|b| b.rect).chain(readout.iter().map(|(r, _)| *r)).fold(Rect::NOTHING, Rect::union);
    #[cfg(test)]
    {
        view.shown = Some(bounds);
    }
    let tick_font = egui::FontId::proportional(TICK_FONT);
    // Label boxes as Qt measures them: every glyph hinted to whole pixels.
    let line = ui.painter().layout_no_wrap("0".to_string(), tick_font.clone(), p.pencil).size().y.ceil();
    let measure = |text: &str| EVec2::new(crate::fonts::layout_width(ui, text, &tick_font), line);
    // The room of the labels along the framed axes: one at an end of the
    // plot area reaches past it by half its size, where the margin holds
    // that. Left of it the y axis's labels stand.
    let x_room = Rangef::new(frame.left() - TICK_OFFSET[0], frame.right() + PLOT_MARGIN);
    let y_room = Rangef::new(outer.top(), frame.bottom() + AXIS_MARGIN + TICK_OFFSET[1] + LABEL_EXTENT);
    let x_ticks = if profile {
        profile_ticks((bounds.min()[0], bounds.max()[0]), frame.width(), |v| transform.position_from_point_x(v), |s| measure(s).x)
    } else {
        axis_ticks(
        (bounds.min()[0], bounds.max()[0]),
        frame.width(),
        log_x,
        axes.x_ticks.map_or(TickSource::Auto { whole: axes.whole_x }, TickSource::Labels),
        |v| transform.position_from_point_x(v),
        |s| measure(s).x,
        x_room,
    )
    };
    let y_ticks = if profile {
        profile_ticks((bounds.min()[1], bounds.max()[1]), frame.height(), |v| transform.position_from_point_y(v), |s| measure(s).y)
    } else {
        axis_ticks(
        (bounds.min()[1], bounds.max()[1]),
        frame.height(),
        log_y,
        axes.y_ticks.map_or(TickSource::Auto { whole: axes.whole_y }, TickSource::Labels),
        |v| transform.position_from_point_y(v),
        |s| measure(s).y * 0.8,
        y_room,
    )
    };

    // The grid: one level, at the major ticks, in the grid grey. The finer
    // tick levels have labels only.
    let painter = ui.painter_at(frame);
    let grid = Stroke::new(Line::Thin.width(), p.grid);
    for (x, _) in x_ticks.levels.iter().take(1).flatten() {
        painter.vline(x.round() + 0.5, frame.y_range(), grid);
    }
    for (y, _) in y_ticks.levels.iter().take(1).flatten() {
        painter.hline(frame.x_range(), y.round() + 0.5, grid);
    }

    let canvas = Canvas { painter: ui.painter_at(frame), transform, log_x, log_y, corner };
    paint(&canvas);
    if let Some(response) = &button {
        paint_autoscale(ui, p, frame, response);
    }
    if let Some((rect, galley)) = readout {
        crate::widgets::halo_label(&ui.painter_at(frame), p, rect.min, galley);
    }

    // Axis lines, tick labels and axis labels.
    let painter = ui.painter_at(outer);
    let line = Stroke::new(Line::Thin.width(), p.rule);
    painter.vline(frame.left() - 0.5, frame.top() - 1.0..=frame.bottom() + 1.0, line);
    painter.hline(frame.left() - 1.0..=frame.right() + 1.0, frame.bottom() + 0.5, line);
    if profile {
        paint_profile_axes(&painter, p, frame, &x_ticks, &y_ticks, axes, &tick_font, &measure);
        // The left gutter widens to the widest y label in view (3000.05 in
        // millimetres), and narrows again with them.
        let widest = y_ticks.levels.iter().flatten().filter(|(y, _)| *y >= frame.top() - 0.5 && *y <= frame.bottom() + 0.5).filter_map(|(_, t)| t.as_ref()).map(|t| measure(t).x).fold(0.0, f32::max);
        let needed = (widest + PROFILE_LABEL_ROOM).ceil().max(size::PROFILE_GUTTER[0]);
        let gutter = axes::text_space(view.gutter_left, needed);
        if gutter != view.gutter_left {
            view.gutter_left = gutter;
            ui.ctx().request_repaint();
        }
        return response.response;
    }
    #[cfg(test)]
    let mut drawn = ChartDrawn { outer: Some(outer), frame: Some(frame), ..ChartDrawn::default() };
    let [y_labels, x_labels] = [((&y_ticks, y_room), true), ((&x_ticks, x_room), false)].map(|(ticks, upright)| paint_tick_labels(&painter, p, frame, ticks, upright, &tick_font, &measure));
    #[cfg(test)]
    {
        drawn.y_labels = y_labels.1;
        drawn.x_labels = x_labels.1;
    }
    let label_font = egui::FontId::proportional(typeface::BASE);
    if !axes.x_label.is_empty() {
        let bottom_axis = view.bottom_text + TICK_OFFSET[1] + LABEL_EXTENT;
        let at = egui::pos2(frame.center().x, frame.bottom() + bottom_axis - 6.0);
        painter.text(at, egui::Align2::CENTER_CENTER, axes.x_label, label_font.clone(), p.pencil);
    }
    if !axes.y_label.is_empty() {
        let galley = painter.layout_no_wrap(axes.y_label.to_string(), label_font, p.pencil);
        // At the plot area's middle; beside a low one as near it as the box
        // holds the title whole.
        let half = galley.size().x / 2.0;
        let (first, last) = (item.top() + half, item.bottom() - half);
        let y = if first <= last { frame.center().y.clamp(first, last) } else { item.center().y };
        let center = egui::pos2(item.left() + AXIS_MARGIN + 6.0, y);
        let at = center + EVec2::new(-galley.size().y / 2.0, galley.size().x / 2.0);
        #[cfg(test)]
        {
            drawn.y_title = Some(Rect::from_min_size(at - EVec2::new(0.0, galley.size().x), EVec2::new(galley.size().y, galley.size().x)));
        }
        painter.add(egui::epaint::TextShape::new(at, galley, p.pencil).with_angle(-std::f32::consts::FRAC_PI_2));
    }
    // The key, a row per line of the band above the plot area, each row
    // ending at the plot area's right edge: a sample of each line, then its
    // name.
    let first = item.top() + top_band(key.len()) / 2.0 - (key.len().saturating_sub(1)) as f32 * typeface::BASE_LINE / 2.0;
    for (r, row) in key.iter().enumerate() {
        let y = first + r as f32 * typeface::BASE_LINE;
        let width: f32 = row.iter().map(|(_, w)| w).sum::<f32>() + row.len().saturating_sub(1) as f32 * size::WIDE_GAP;
        let mut x = frame.right() - width;
        for &(i, w) in row {
            let entry = &axes.key[i];
            entry.pattern.draw(&painter, &[egui::pos2(x, y), egui::pos2(x + size::KEY_SAMPLE, y)], entry.stroke);
            painter.text(egui::pos2(x + size::KEY_SAMPLE + size::LABEL_GAP, y), egui::Align2::LEFT_CENTER, entry.name, key_font.clone(), p.pencil);
            #[cfg(test)]
            drawn.key.push(Rect::from_min_size(egui::pos2(x, y - typeface::BASE_LINE / 2.0), EVec2::new(w, typeface::BASE_LINE)));
            x += w + size::WIDE_GAP;
        }
    }
    #[cfg(test)]
    {
        view.drawn = drawn;
    }
    let left_text = axes::text_space(view.left_text, y_labels.0);
    let bottom_text = axes::text_space(view.bottom_text, x_labels.0.max(18.0));
    if (left_text, bottom_text) != (view.left_text, view.bottom_text) {
        view.left_text = left_text;
        view.bottom_text = bottom_text;
        ui.ctx().request_repaint();
    }
    response.response
}

/// The profile's ticks along an axis showing `range` on `length` points:
/// one level, at the finest step of 1, 2 or 5 times a power of ten that
/// keeps them 48 points apart and each label clear of the next.
fn profile_ticks(range: (f64, f64), length: f32, to_screen: impl Fn(f64) -> f32, measure: impl Fn(&str) -> f32) -> AxisTicks {
    let (lo, hi) = (range.0.min(range.1), range.0.max(range.1));
    let span = hi - lo;
    if !(span > 0.0 && span.is_finite() && length > 0.0) {
        return AxisTicks { levels: vec![vec![]] };
    }
    let per = f64::from(length) / span;
    let mut decade = 10f64.powf((f64::from(size::PROFILE_TICK_MIN) / per).log10().floor() - 1.0);
    for _ in 0..12 {
        for factor in [1.0, 2.0, 5.0] {
            let step = factor * decade;
            let room = (step * per) as f32;
            if room < size::PROFILE_TICK_MIN {
                continue;
            }
            // Whole multiples of the step: zero is exactly zero.
            let (first, last) = ((lo / step).ceil() as i64, (hi / step).floor() as i64);
            let level = axes::Level { spacing: Some(step), values: (first..=last).map(|k| k as f64 * step).collect() };
            let labels = axes::linear_labels(std::slice::from_ref(&level)).concat();
            if labels.iter().all(|l| measure(l) + size::LABEL_GAP <= room) {
                return AxisTicks { levels: vec![level.values.iter().zip(labels).map(|(&v, l)| (to_screen(v), Some(l))).collect()] };
            }
        }
        decade *= 10.0;
    }
    AxisTicks { levels: vec![vec![]] }
}

/// What the profile's left gutter holds besides its widest y label: the
/// tick, the gap to the label and the inset from the window's edge.
const PROFILE_LABEL_ROOM: f32 = size::AXIS_TICK + 2.0 + size::CONTROL_GAP;

/// The profile's axes: ticks pointing out from the axis lines, a label at
/// each, and the axis titles written level in the left gutter, "y/c" at
/// its top and "x/c" at its foot, so they are never turned or cut.
#[allow(clippy::too_many_arguments)]
fn paint_profile_axes(
    painter: &egui::Painter,
    p: &Palette,
    frame: Rect,
    x_ticks: &AxisTicks,
    y_ticks: &AxisTicks,
    axes: &Axes,
    font: &egui::FontId,
    measure: &dyn Fn(&str) -> EVec2,
) {
    let line = Stroke::new(Line::Thin.width(), p.rule);
    let gap = 2.0;
    let title_line = typeface::MICRO_LINE;
    // The y title stands 2 points under the profile's top.
    let title_top = frame.top() - size::PROFILE_GUTTER[3] + Line::Thick.width();
    for (y, text) in y_ticks.levels.iter().flatten() {
        if *y < frame.top() - 0.5 || *y > frame.bottom() + 0.5 {
            continue;
        }
        let y = y.round() + 0.5;
        painter.hline(frame.left() - size::AXIS_TICK..=frame.left(), y, line);
        let Some(text) = text else { continue };
        let half = measure(text).y / 2.0;
        // Clear of the title at the top of the gutter.
        if y - half < title_top + title_line || y + half > frame.bottom() + 0.5 {
            continue;
        }
        painter.text(egui::pos2(frame.left() - size::AXIS_TICK - gap, y), egui::Align2::RIGHT_CENTER, text, font.clone(), p.pencil);
    }
    for (x, text) in x_ticks.levels.iter().flatten() {
        if *x < frame.left() - 0.5 || *x > frame.right() + 0.5 {
            continue;
        }
        let x = x.round() + 0.5;
        painter.vline(x, frame.bottom()..=frame.bottom() + size::AXIS_TICK, line);
        let Some(text) = text else { continue };
        let half = measure(text).x / 2.0;
        if x - half < frame.left() - gap || x + half > frame.right() + size::PROFILE_GUTTER[1] {
            continue;
        }
        painter.text(egui::pos2(x, frame.bottom() + size::AXIS_TICK + 1.0), egui::Align2::CENTER_TOP, text, font.clone(), p.pencil);
    }
    let right = frame.left() - size::AXIS_TICK - gap;
    painter.text(egui::pos2(right, title_top), egui::Align2::RIGHT_TOP, axes.y_label, font.clone(), p.pencil);
    painter.text(egui::pos2(right, frame.bottom() + size::AXIS_TICK + 1.0), egui::Align2::RIGHT_TOP, axes.x_label, font.clone(), p.pencil);
}

/// Paints items through a plot's transform.
pub struct Canvas {
    painter: egui::Painter,
    transform: PlotTransform,
    log_x: bool,
    log_y: bool,
    /// What the autoscale button and the zoom readout, drawn over the
    /// items, cover (nothing while the view follows the data).
    corner: Rect,
}

/// Marker shapes.
#[derive(Clone, Copy)]
pub enum Marker {
    Circle,
    Square,
    /// Two strokes from corner to corner of a square.
    Cross,
}

impl Canvas {
    fn screen(&self, p: [f64; 2]) -> Option<Pos2> {
        let axis = |v: f64, log: bool| {
            if log {
                if v > 0.0 {
                    Some(v.log10())
                } else {
                    None
                }
            } else {
                Some(v)
            }
        };
        let x = axis(p[0], self.log_x)?;
        let y = axis(p[1], self.log_y)?;
        (x.is_finite() && y.is_finite()).then(|| self.transform.position_from_point(&PlotPoint::new(x, y)))
    }

    /// A polyline in one of the line grammar's patterns, broken where
    /// points are missing: each part between them is a line of its own.
    pub fn polyline(&self, points: impl IntoIterator<Item = [f64; 2]>, stroke: Stroke, line: Line) {
        let mut part: Vec<Pos2> = Vec::new();
        for p in points {
            match self.screen(p) {
                Some(q) => part.push(q),
                None => line.draw(&self.painter, &std::mem::take(&mut part), stroke),
            }
        }
        line.draw(&self.painter, &part, stroke);
    }

    pub fn segments(&self, segments: &[[Vec2; 2]], stroke: Stroke) {
        for [a, b] in segments {
            if let (Some(a), Some(b)) = (self.screen([a.x, a.y]), self.screen([b.x, b.y])) {
                self.painter.line_segment([a, b], stroke);
            }
        }
    }

    pub fn markers(&self, points: impl IntoIterator<Item = [f64; 2]>, marker: Marker, side: f32, fill: Color32, stroke: Stroke) {
        let r = side / 2.0;
        for p in points {
            let Some(c) = self.screen(p) else { continue };
            match marker {
                Marker::Circle => {
                    // egui strokes outside the radius; pyqtgraph centers the pen on it.
                    self.painter.circle(c, (r - stroke.width / 2.0).max(0.5), fill, stroke);
                }
                Marker::Cross => {
                    self.painter.line_segment([c - EVec2::splat(r), c + EVec2::splat(r)], stroke);
                    self.painter.line_segment([c + EVec2::new(-r, r), c + EVec2::new(r, -r)], stroke);
                }
                Marker::Square => {
                    self.painter.rect(Rect::from_center_size(c, EVec2::splat(side)), 0.0, fill, stroke, egui::StrokeKind::Middle);
                }
            }
        }
    }

    /// Dots `diameter` wide as they show, inside a `halo`.
    pub fn dots(&self, points: impl IntoIterator<Item = [f64; 2]>, diameter: f32, fill: Color32, halo: Stroke) {
        self.markers(points, Marker::Circle, diameter + halo.width, fill, halo);
    }

    /// Ticks across a curve, `length` long: at each point, square to the
    /// curve's direction there (both in plot values) as the screen shows it.
    pub fn ticks(&self, at: impl IntoIterator<Item = ([f64; 2], [f64; 2])>, length: f32, stroke: Stroke) {
        let reach = self.transform.bounds().width().abs().max(f64::MIN_POSITIVE) * 1e-3;
        for (point, direction) in at {
            let norm = direction[0].hypot(direction[1]);
            if norm.is_nan() || norm <= 0.0 {
                continue;
            }
            let ahead = [point[0] + direction[0] / norm * reach, point[1] + direction[1] / norm * reach];
            let (Some(a), Some(b)) = (self.screen(point), self.screen(ahead)) else { continue };
            let along = (b - a).normalized();
            let across = EVec2::new(-along.y, along.x) * (length / 2.0);
            self.painter.line_segment([a - across, a + across], stroke);
        }
    }

    pub fn frame(&self) -> Rect {
        *self.transform.frame()
    }

    /// Where `x` is across the screen (whatever the y axis holds).
    fn screen_x(&self, x: f64) -> Option<f32> {
        let x = if self.log_x { Some(x).filter(|x| *x > 0.0)?.log10() } else { x };
        let y = self.transform.bounds().center().y;
        x.is_finite().then(|| self.transform.position_from_point(&PlotPoint::new(x, y)).x)
    }
}

/// The part of `line` inside `rect`: the ends of each segment's part there.
fn inside(line: &[Pos2], rect: Rect) -> impl Iterator<Item = Pos2> + '_ {
    line.windows(2).filter_map(move |w| crate::theme::clip_segment(w[0], w[1], rect).map(|(t0, t1)| [w[0].lerp(w[1], t0), w[0].lerp(w[1], t1)])).flatten()
}

fn xy(p: &Vec2) -> [f64; 2] {
    [p.x, p.y]
}

/// Comb settings: the quantity, the law its teeth follow, the scale
/// (automatic, or fixed at `height` chords where the quantity is 1) and
/// how many teeth a section has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CombSettings {
    pub quantity: Quantity,
    pub law: CombLaw,
    /// The automatic scale: the median tooth is 8 points on screen at any
    /// zoom. Off, `height` sets it.
    pub auto: bool,
    pub height: f64,
    pub density: usize,
}

impl Default for CombSettings {
    fn default() -> Self {
        CombSettings { quantity: Quantity::Curvature, law: CombLaw::Compressed, auto: true, height: 0.05, density: 250 }
    }
}

/// Points the curve is drawn through in each section, unless set otherwise.
pub const CURVE_DENSITY: usize = 1000;
/// The densities the curve's Density field takes: a chord at the least.
pub const CURVE_DENSITIES: (usize, usize) = (2, 100_000);

/// A junction's chip, on the profile and the trace alike: its text ("G3",
/// "G0, corner"), its tooltip, and whether a jump measured there
/// contradicts the continuity it was fitted with (an alert border).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct JunctionChip {
    pub text: String,
    pub tip: String,
    pub caution: bool,
}

impl JunctionChip {
    /// The chip of the junction at the place `at`, of continuity `label`
    /// and joined by Corners or not, on a fit or a `mix`: its tooltip says
    /// so with what is `measured` there ([`junction_texts`]), under the
    /// jump that contradicts the continuity.
    ///
    /// [`junction_texts`]: spline_airfoil_designer::analysis::junction_texts
    pub fn new(at: &str, label: &str, corner: bool, measured: Option<&[String; 4]>, mix: bool, caution: Option<&str>) -> Self {
        use crate::i18n::tf;
        let text = if corner { tf("window-chip-corner", &[("label", label.into())]) } else { label.to_string() };
        let mut args = vec![("at", at.into()), ("label", label.into()), ("mix", if mix { "yes" } else { "no" }.into())];
        let mut tip = match measured {
            Some([gap, angle, dk, ddk]) => {
                args.extend([("gap", gap.as_str().into()), ("angle", angle.as_str().into()), ("dk", dk.as_str().into()), ("ddk", ddk.as_str().into())]);
                tf("window-junction-fitted-measured", &args)
            }
            None => tf("window-junction-fitted", &args),
        };
        if let Some(caution) = caution {
            tip = format!("{caution}\n{tip}");
        }
        JunctionChip { text, tip, caution: caution.is_some() }
    }
}

/// What the profile shows of the shown run beside its curve, as the app
/// knows it on this frame.
#[derive(Debug, Clone, Default)]
pub struct ProfileFacts {
    /// Each junction's chip ("G3", "G0, corner"), in order; none where
    /// the run does not say.
    pub junctions: Vec<JunctionChip>,
    /// The worst point, where it is shown: always on a miss, else with
    /// the deviation.
    pub worst: Option<WorstPoint>,
    /// The data points selected in the Points tab.
    pub selected_points: Vec<usize>,
    /// The control points selected there.
    pub selected_controls: Vec<Vec2>,
    /// Decimals of the file's coordinates, for the readout of a point.
    pub decimals: usize,
    /// The shown run is aligned to its curve: its chord line is the curve's,
    /// not the data's.
    pub on_curve_chord: bool,
    /// The run needs the user for a tolerance missed, as its lamp in the
    /// report says ([`crate::app::App::attention`]): only then is a whisker
    /// or the worst point beyond the tolerance a miss.
    pub missed: bool,
}

/// The data point farthest from the curve.
#[derive(Debug, Clone, PartialEq)]
pub struct WorstPoint {
    pub index: usize,
    /// Beyond the tolerance: a miss, drawn in alert with its callout.
    pub beyond: bool,
    /// "Max deviation 8.24e-06, 4.1 times the tolerance".
    pub callout: String,
}

/// A compared run (design language, Plot items: Compared runs): another
/// selected run of the shown run's airfoil, drawn beside it on the profile and
/// in the trace.
#[derive(Debug, Clone, Default)]
pub struct ComparedRun {
    /// "run 9410", "run 9410, cancelled".
    pub label: String,
    /// "Run 9410: 2 × 11 control points, max deviation 8.244e-06. Click
    /// to show it."
    pub tooltip: String,
    pub curves: Vec<BSpline>,
    /// The curve sampled as the shown curve is, a polyline a section; none
    /// while the profile's curves are off.
    pub sampled: Vec<Vec<Vec2>>,
    /// Each data point's foot on its curves (section, parameter) and its
    /// signed deviation from them, outward positive.
    pub feet: Vec<(usize, f64)>,
    /// None of a source of a mix ([`Self::source`]).
    pub deviation: Vec<f64>,
}

impl ComparedRun {
    /// `curves` measured against `data`: sampled `density` points a
    /// section, with each data point's foot and deviation.
    pub fn of(label: String, tooltip: String, curves: Vec<BSpline>, data: &[Vec2], density: usize) -> Self {
        let sampled = curves.iter().map(|c| c.points(&linspace(0.0, 1.0, density.clamp(CURVE_DENSITIES.0, CURVE_DENSITIES.1)))).collect();
        let (feet, deviation) = if curves.is_empty() || data.len() < 2 {
            (vec![], vec![])
        } else {
            let f = foot_points(data, &curves);
            let sign = orientation(data);
            (f.curve.iter().copied().zip(f.parameter.iter().copied()).collect(), f.distance.iter().map(|d| d * sign).collect())
        };
        ComparedRun { label, tooltip, curves, sampled, feet, deviation }
    }

    /// A fit mixed, under the mix [`MainPlot::show_outline`] shows at the
    /// parameters `at`: a place of the mix is the weighted sum of the fits'
    /// places at its parameter, so those are the ones beside it in the
    /// trace.
    pub fn source(label: String, tooltip: String, curves: Vec<BSpline>, at: &[f64], density: usize) -> Self {
        let feet = outline_places(curves.len(), at);
        ComparedRun { feet, ..Self::of(label, tooltip, curves, &[], density) }
    }
}

/// What the profile drew on the last frame: where the hover and the
/// tooltips find it, and what the tests read.
#[derive(Debug, Clone, Default)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct Drawn {
    transform: Option<PlotTransform>,
    /// The data points on screen.
    pub(crate) data: Vec<Pos2>,
    /// The curve on screen, a polyline a section.
    pub(crate) curve: Vec<Vec<Pos2>>,
    /// The junction chips: where, their text and tooltip.
    pub chips: Vec<(Rect, String, String, bool)>,
    /// The key's lines and where it stands; none, no corner was free.
    pub key: Vec<String>,
    pub key_rect: Option<Rect>,
    /// The worst point's target, and its callout where shown.
    pub worst: Option<Pos2>,
    pub callout: Option<(Rect, String)>,
    /// The probe's ring, and the data point under the pointer (on it or
    /// the curve at its foot); whether the curve was clicked there, which
    /// pins the probe.
    pub probe: Option<Pos2>,
    pub probe_hover: Option<usize>,
    pub probe_clicked: bool,
    /// Zoomed with the worst point out of view: the triangle at the plot
    /// area's edge that points to it.
    pub worst_away: Option<Rect>,
    /// The worst point's target (or the triangle pointing to it) was
    /// clicked: the profile goes there, as Z does.
    pub worst_clicked: bool,
    /// The compared runs' curves on screen and their labels; the one
    /// under the pointer, and the one clicked.
    pub(crate) compared: Vec<Vec<Vec<Pos2>>>,
    pub compared_labels: Vec<(Rect, String)>,
    /// The compared run of each label (not every run has one).
    pub(crate) compared_label_runs: Vec<usize>,
    pub compared_hover: Option<usize>,
    pub compared_clicked: Option<usize>,
    /// The data drawn as dots (too dense for rings).
    pub dots: bool,
    /// Comb teeth cut at the clip.
    pub clipped_teeth: usize,
    #[cfg(test)]
    pub deviation: Option<Deviation>,
    /// The readout of the point under the pointer.
    pub hover: Option<String>,
    /// The tolerance line as drawn, in data units.
    pub tolerance_line: Vec<Vec2>,
    /// Points on screen a data unit.
    pub scale: f64,
    /// The plot's own id: F6 gives it the keys.
    pub id: Option<egui::Id>,
    /// The layers that drew something, back to front.
    pub layers: Vec<&'static str>,
}

impl Drawn {
    /// Of the `places` a label can stand, the one with the least of the
    /// curve and the data under it, the first of those with as little: which
    /// one, and how much is under it, in points along the curve (a data
    /// point as wide as its ring). A place that meets another label or the
    /// floating `notice` counts as covering all, so it is taken only where
    /// every one does.
    fn clearest(&self, places: &[Rect], notice: Option<Rect>) -> Option<(usize, f32)> {
        let labels = self.chips.iter().map(|c| c.0).chain(self.compared_labels.iter().map(|l| l.0)).chain(self.callout.iter().map(|c| c.0));
        let taken: Vec<Rect> = labels.chain(self.key_rect).chain(notice).collect();
        let under = |r: &Rect| {
            if taken.iter().any(|t| t.intersects(*r)) {
                return f32::INFINITY;
            }
            let along = |w: &[Pos2]| crate::theme::clip_segment(w[0], w[1], *r).map_or(0.0, |(t0, t1)| (t1 - t0) * w[0].distance(w[1]));
            let curve: f32 = self.curve.iter().flat_map(|s| s.windows(2)).map(along).sum();
            curve + size::DATA_RING * self.data.iter().filter(|q| r.contains(**q)).count() as f32
        };
        let mut least: Option<(usize, f32)> = None;
        for (i, under) in places.iter().map(under).enumerate() {
            if least.is_none_or(|(_, l)| under < l) {
                least = Some((i, under));
            }
            if under == 0.0 {
                break;
            }
        }
        least
    }
}

/// The main plot, the profile: the data, the fit and its overlays, drawn
/// in the design language's order (Plot items: Drawing order).
pub struct MainPlot {
    pub view: View,
    /// Draw the fitted curve.
    pub show_curve: bool,
    /// Points the curve is drawn through in each section, evenly spaced
    /// along its parameter.
    pub curve_density: usize,
    /// Draw the control points and the lines joining them.
    pub show_polygon: bool,
    pub show_knots: bool,
    pub comb_on: bool,
    pub comb: CombSettings,
    /// Mark the curvature points: the extrema the report counts and the
    /// inflections.
    pub show_extrema: bool,
    pub deviation_on: bool,
    /// The automatic deviation scale: a deviation as large as the
    /// reference (the tolerance, else the largest) is 14 points long at
    /// any zoom. Off, `deviation_scale` sets it.
    pub deviation_auto: bool,
    /// Deviation whiskers and the tolerance line are this many times the
    /// real distance, at the fixed scale.
    pub deviation_scale: f64,
    /// Mixing's, whose data are points of the mix's curve: no deviation is
    /// drawn or read out, whatever `deviation_on` keeps for the fits.
    pub of_mix: bool,
    data: Vec<Vec2>,
    /// The chord of the data: drawn, but for a run aligned to its curve
    /// ([`ProfileFacts::on_curve_chord`]), and what lengths are given in:
    /// the tolerance (in chords) is drawn in the units of the data, a
    /// deviation said in chords.
    frame: ChordFrame,
    /// The data lie at unit chord and level: the axes say x/c and y/c.
    unit_chord: bool,
    /// The median distance between neighbouring data points.
    data_spacing: f64,
    curves: Vec<BSpline>,
    sampled: Vec<Vec<Vec2>>,
    /// The curve on screen is not a finished result (a step of a running
    /// fit, a cancelled run): drawn long-dashed.
    provisional: bool,
    /// The knots on the curve, with the curve's direction there.
    knots: Vec<(Vec2, Vec2)>,
    /// The curvature extrema with their section.
    pub(crate) extrema: Vec<(usize, Vec2)>,
    /// The inflections (curvature changes sign) with their section.
    pub(crate) inflections: Vec<(usize, Vec2)>,
    pub(crate) comb_teeth: Option<CombTeeth>,
    /// The sidebar's tolerance while it is the fit's goal, in chords.
    tolerance: Option<f64>,
    /// The tolerance line as last drawn: the data moved out by the
    /// reference length.
    pub(crate) tolerance_line: Vec<Vec2>,
    /// Foot points of the data on the shown curves, measured when the
    /// deviation or a point's readout first needs them.
    feet: Option<FootPoints>,
    /// Counts every change of the data or the curves, so what is measured
    /// of them elsewhere (the trace) knows when to measure again.
    generation: u64,
    /// Where the probe stands: ringed in ink, and once more when pinned.
    pub probe: Option<Vec2>,
    pub probe_pinned: bool,
    /// The compared runs, drawn under the curve (layer 7); the key's
    /// line where not all are drawn ("3 of 5 selected runs drawn"); the
    /// one drawn in ink (its row under the pointer in the log).
    pub compared: std::rc::Rc<Vec<ComparedRun>>,
    pub compared_note: Option<String>,
    pub compared_ink: Option<usize>,
    /// The compared lines are the sources of a mix (the Mixing view's
    /// profile): drawn in the chord line's `rule` rather than pencil, so
    /// the mix stands out, and labelled only while lit (in ink).
    pub compared_as_sources: bool,
    /// Whether the compared lines are drawn (the Mixing view's toggle).
    pub show_compared: bool,
    /// The plot's id among the window's plots ("main_plot", "mix_plot"):
    /// its view, its keys and its chips' ids are its own.
    pub name: &'static str,
    /// Counts every change of the data points.
    data_stamp: u64,
    /// A notice floating over the frame's top left: the data stays below
    /// it, and the key and the callout out of its way.
    pub notice: Option<Rect>,
    /// What the last frame drew.
    pub drawn: Drawn,
    /// The curve cleared since the last frame: one shown before the next
    /// takes its place.
    before: Option<(Outline, Option<Law>)>,
    morph: Option<Morph>,
}

/// What a comb's teeth are measured against ([`comb_scale`]): the chord and
/// the reference.
type Law = (f64, f64);

/// The curve and its comb on their way from the ones shown before, drawn as
/// they are now ([`Outline::drawn_as`]).
struct Morph {
    from: Outline,
    start: Option<f64>,
    /// How far they have come, as last drawn.
    at: f32,
}

impl Default for MainPlot {
    fn default() -> Self {
        MainPlot {
            view: View::default(),
            show_curve: true,
            curve_density: CURVE_DENSITY,
            show_polygon: true,
            show_knots: false,
            comb_on: false,
            comb: CombSettings::default(),
            show_extrema: false,
            deviation_on: false,
            deviation_auto: true,
            deviation_scale: 100.0,
            of_mix: false,
            data: vec![],
            frame: ChordFrame::UNIT,
            unit_chord: true,
            data_spacing: 0.0,
            curves: vec![],
            sampled: vec![],
            provisional: false,
            knots: vec![],
            extrema: vec![],
            inflections: vec![],
            comb_teeth: None,
            tolerance: None,
            tolerance_line: vec![],
            feet: None,
            notice: None,
            generation: 0,
            probe: None,
            compared: Default::default(),
            compared_note: None,
            compared_ink: None,
            compared_as_sources: false,
            show_compared: true,
            name: "main_plot",
            probe_pinned: false,
            data_stamp: 0,
            drawn: Drawn::default(),
            before: None,
            morph: None,
        }
    }
}

/// The places of the outline of `sections` curves, each (section,
/// parameter) of `at`, a junction the end of the section before it.
fn outline_places(sections: usize, at: &[f64]) -> Vec<(usize, f64)> {
    (0..sections).flat_map(|k| at.iter().skip(usize::from(k > 0)).map(move |&u| (k, u))).collect()
}

/// Whether two airfoils' bounds are of about one size: neither is more
/// than twice the other across.
fn alike(a: &PlotBounds, b: &PlotBounds) -> bool {
    const AT_MOST: f64 = 2.0;
    let across = |b: &PlotBounds| b.width().max(b.height());
    let (a, b) = (across(a), across(b));
    a > 0.0 && b > 0.0 && a <= AT_MOST * b && b <= AT_MOST * a
}

/// Whether two bounds share some of the plane.
fn overlap(a: &PlotBounds, b: &PlotBounds) -> bool {
    a.min()[0] <= b.max()[0] && b.min()[0] <= a.max()[0] && a.min()[1] <= b.max()[1] && b.min()[1] <= a.max()[1]
}

/// Whether all of `b` is within `a`.
fn holds(a: &PlotBounds, b: &PlotBounds) -> bool {
    (0..2).all(|k| a.min()[k] <= b.min()[k] && b.max()[k] <= a.max()[k])
}

/// The median distance between neighbouring points.
fn median_spacing(coords: &[Vec2]) -> f64 {
    let mut gaps: Vec<f64> = coords.windows(2).map(|w| (w[1] - w[0]).norm()).collect();
    gaps.sort_by(f64::total_cmp);
    gaps.get(gaps.len() / 2).copied().unwrap_or(0.0)
}

impl MainPlot {
    /// New data points: clears every fit item. An empty plot fits its
    /// range to them. A plot that shows an airfoil keeps its view when
    /// another of about its size takes its place where the view shows it
    /// (whole, unless the user zoomed or panned), so that one airfoil after
    /// the other shows in the same frame; autoscale (a double-click, the
    /// button) fits the range to the new one. One the view would not show
    /// so (cut off, elsewhere, or in other units: millimetres after a unit
    /// chord) is fitted.
    pub fn set_data(&mut self, coords: &[Vec2]) {
        let shown = !self.data.is_empty();
        self.clear_items();
        self.data_stamp += 1;
        self.data = coords.to_vec();
        self.frame = ChordFrame::of(coords);
        self.unit_chord = coords.is_empty() || ChordFrame::at_unit_chord(coords);
        self.data_spacing = median_spacing(coords);
        let bounds = bounds_of(coords.iter().map(xy));
        self.hold_or_fit(shown, bounds);
    }

    /// The view for other data within `bounds`: held if it `may` be and it
    /// stays for them ([`View::stays_for`]), else fitted to them.
    fn hold_or_fit(&mut self, may: bool, bounds: Option<PlotBounds>) {
        let shown = self.view.arrives_at(self.drawn.transform.map(|t| *t.bounds()));
        if may && bounds.is_some_and(|b| self.view.stays_for(shown, &b)) {
            self.view.hold(bounds);
            return;
        }
        // To data of about the size of those before the view moves, and the
        // curve with it; any others are another picture, shown at once.
        let moves = self.view.home.zip(bounds).is_some_and(|(home, b)| alike(&home, &b) && overlap(&home, &b));
        self.view.fit(bounds);
        self.view.follow = true;
        self.view.asked = moves;
        if !moves {
            (self.view.way, self.before, self.morph) = (None, None, None);
        }
    }

    /// The curve as it is drawn and what its teeth are measured against, to
    /// go on from: none of a running fit's step or a cancelled run, which
    /// follow each other at once.
    fn leave(&mut self) {
        if !self.provisional && !self.curves.is_empty() {
            self.before = Some((self.moving().unwrap_or_else(|| self.outline()), self.comb_teeth.as_ref().map(|t| (t.chord.length, t.reference))));
        }
        self.morph = None;
    }

    fn outline(&self) -> Outline {
        Outline { points: self.sampled.clone(), teeth: self.comb_teeth.as_ref().map_or(vec![], |t| t.sections.clone()) }
    }

    /// The curve on its way, where it is.
    fn moving(&self) -> Option<Outline> {
        self.morph.as_ref().map(|m| m.from.towards(&self.outline(), f64::from(m.at)))
    }

    /// Since when the curve is on its way from the one before, and how far
    /// it has come, as last drawn: the trace goes with it.
    pub fn on_its_way(&self) -> Option<(f64, f64)> {
        self.morph.as_ref().and_then(|m| Some((m.start?, f64::from(m.at))))
    }

    /// The curve and its comb go from the ones before to those measured now.
    fn arrive(&mut self) {
        let Some((mut from, law)) = self.before.take().filter(|_| !self.provisional) else { return };
        // The old teeth in the terms of the new comb: as long as they were.
        if let (Some((chord, reference)), Some(teeth)) = (law, &self.comb_teeth) {
            let factor = if self.comb.auto { teeth.reference / reference } else { chord / teeth.chord.length };
            from.teeth.iter_mut().flatten().for_each(|t| t.value *= if factor.is_finite() { factor } else { 0.0 });
        }
        let to = self.outline();
        let from = from.drawn_as(&to);
        self.morph = (from != to).then_some(Morph { from, start: None, at: 0.0 });
    }

    /// Shows `curves` fitted to no points (the Mixing view's profile),
    /// listed counterclockwise; none, nothing. Their outline, each curve at
    /// the parameters `at` (0 to 1) and a junction once, stands in for the
    /// data: the probe's places, the trace's stations, the chord line and
    /// the axes' names (x/c and y/c at unit chord) are of it. It is not
    /// drawn.
    pub fn show_outline(&mut self, curves: Vec<BSpline>, at: &[f64]) {
        self.data.clear();
        self.show_curves(curves, false);
        let places = outline_places(self.curves.len(), at);
        self.data = places.iter().map(|&(k, u)| self.curves[k].point(u)).collect();
        self.data_stamp += 1;
        self.frame = ChordFrame::of(&self.data);
        self.unit_chord = self.data.is_empty() || ChordFrame::at_unit_chord(&self.data);
        // Each point is its own foot: measured on nothing.
        self.feet = (!self.data.is_empty()).then(|| {
            let (curve, parameter): (Vec<usize>, Vec<f64>) = places.into_iter().unzip();
            FootPoints {
                distance: vec![0.0; curve.len()],
                foot: self.data.clone(),
                normal: curve.iter().zip(&parameter).map(|(&k, &u)| right_normal(self.curves[k].derivative(u, 1))).collect(),
                curve,
                parameter,
            }
        });
    }

    /// Fits the view to `extent` (every line drawn, where there are no
    /// data points to fit it to); a view the user zoomed or panned is held
    /// where it shows some of lines of about the size of those before.
    pub fn fit_view_to(&mut self, extent: &[Vec2]) {
        self.hold_or_fit(!self.view.follow, bounds_of(extent.iter().map(xy)));
    }

    /// A profile whose compared runs are the sources of what it shows
    /// (the Mixing view's: the fits mixed under the mix), drawn as `name`.
    pub fn of_sources(name: &'static str) -> MainPlot {
        MainPlot { name, compared_as_sources: true, of_mix: true, ..Default::default() }
    }

    /// Takes the display choices of `from` (the legend strip's toggles and
    /// their settings, which the Fitting and Mixing profiles share),
    /// measuring again what they change.
    pub fn take_display(&mut self, from: &MainPlot) {
        let curve = (self.show_curve, self.curve_density) != (from.show_curve, from.curve_density);
        let knots = self.show_knots != from.show_knots;
        let comb = (self.comb_on, self.comb.quantity, self.comb.density) != (from.comb_on, from.comb.quantity, from.comb.density);
        let extrema = self.show_extrema != from.show_extrema;
        let deviation = self.deviation_on != from.deviation_on;
        self.show_curve = from.show_curve;
        self.curve_density = from.curve_density;
        self.show_polygon = from.show_polygon;
        self.show_knots = from.show_knots;
        self.comb_on = from.comb_on;
        self.comb = from.comb;
        self.show_extrema = from.show_extrema;
        self.deviation_on = from.deviation_on;
        self.deviation_auto = from.deviation_auto;
        self.deviation_scale = from.deviation_scale;
        if curve {
            self.refresh_curve();
        }
        if knots {
            self.refresh_knots();
        }
        if comb {
            self.refresh_comb();
        }
        if extrema {
            self.refresh_extrema();
        }
        if deviation {
            self.refresh_deviation();
        }
    }

    /// The curve on screen, sampled, as drawn.
    #[cfg(test)]
    pub fn sampled(&self) -> &[Vec<Vec2>] {
        &self.sampled
    }

    /// The profile's left gutter, which the trace under it shares: as
    /// wide as the y labels in view need.
    pub fn left_gutter(&self) -> f32 {
        self.view.gutter_left
    }

    /// Whether the axes say x/c and y/c: the data lie at unit chord and
    /// level.
    #[cfg(test)]
    pub fn axes_in_chords(&self) -> bool {
        self.unit_chord
    }

    /// Whether a curve is shown (a fit's, or a running fit's step).
    pub fn has_curve(&self) -> bool {
        !self.curves.is_empty()
    }

    /// Whether data points are shown.
    pub fn has_data(&self) -> bool {
        !self.data.is_empty()
    }

    /// How many data points there are.
    pub fn data_len(&self) -> usize {
        self.data.len()
    }

    /// Removes the curve, polygon, knots and overlays (not the data).
    pub fn clear_items(&mut self) {
        self.leave();
        self.generation += 1;
        self.probe = None;
        self.curves.clear();
        self.sampled.clear();
        self.knots.clear();
        self.comb_teeth = None;
        self.extrema.clear();
        self.inflections.clear();
        self.feet = None;
    }

    /// Shows a finished fit; `cancelled` draws it long-dashed, as the step
    /// it ended on rather than a result.
    pub fn show_curves(&mut self, curves: Vec<BSpline>, cancelled: bool) {
        self.show_curves_of(curves, cancelled);
    }

    /// Shows a step of a running fit: provisional, long-dashed.
    pub fn show_live_curves(&mut self, curves: Vec<BSpline>) {
        self.show_curves_of(curves, true);
    }

    fn show_curves_of(&mut self, curves: Vec<BSpline>, provisional: bool) {
        self.leave();
        self.generation += 1;
        self.provisional = provisional;
        self.feet = None;
        self.curves = curves;
        self.refresh_curve();
        self.refresh_knots();
        self.refresh_extrema();
        self.measure_comb();
        self.refresh_deviation();
        self.arrive();
    }

    /// Whether the curve on screen is drawn long-dashed: a step of a
    /// running fit, or a cancelled run.
    #[cfg(test)]
    pub fn provisional(&self) -> bool {
        self.provisional && !self.curves.is_empty()
    }

    /// Where the data points were on screen on the last frame.
    #[cfg(test)]
    pub fn data_on_screen(&self) -> &[Pos2] {
        &self.drawn.data
    }

    /// The points the curve is drawn through, when it is shown.
    pub fn refresh_curve(&mut self) {
        self.morph = None;
        let density = self.curve_density.clamp(CURVE_DENSITIES.0, CURVE_DENSITIES.1);
        self.sampled = if self.show_curve { self.curves.iter().map(|c| c.points(&linspace(0.0, 1.0, density))).collect() } else { vec![] };
    }

    /// How many points the curve on screen is drawn through, all sections.
    #[cfg(test)]
    pub fn curve_points(&self) -> usize {
        self.sampled.iter().map(Vec::len).sum()
    }

    /// How many points the deviation on screen draws beyond the tolerance.
    #[cfg(test)]
    pub fn misses(&self) -> usize {
        match (&self.feet, self.tolerance_length()) {
            (Some(feet), Some(t)) if self.deviation_on => feet.distance.iter().filter(|d| !spline_airfoil_designer::analysis::keeps_within(d.abs(), t)).count(),
            _ => 0,
        }
    }

    /// The curvature points: extrema and inflections, when shown.
    pub fn refresh_extrema(&mut self) {
        (self.extrema, self.inflections) = (vec![], vec![]);
        if self.show_extrema && !self.curves.is_empty() {
            let profile = CurvatureProfile::of(&self.curves);
            let place = |s: usize, u: f64| (s, self.curves[s].point(u));
            self.extrema = profile.extrema().into_iter().map(|(s, u, _)| place(s, u)).collect();
            self.inflections = profile.inflections().into_iter().map(|(s, u)| place(s, u)).collect();
        }
    }

    pub fn refresh_knots(&mut self) {
        self.knots = if self.show_knots {
            self.curves.iter().flat_map(|c| distinct(&c.knots).into_iter().map(|u| (c.point(u), c.derivative(u, 1))).collect::<Vec<_>>()).collect()
        } else {
            vec![]
        };
    }

    /// The comb's teeth, measured again when the curve, the quantity or
    /// the density changes (the law and the scale apply as it is drawn).
    /// It goes from the comb before, or grows out of the curve.
    pub fn refresh_comb(&mut self) {
        self.leave();
        self.measure_comb();
        self.arrive();
    }

    fn measure_comb(&mut self) {
        self.comb_teeth = (self.comb_on && !self.curves.is_empty()).then(|| comb_teeth(&self.curves, self.comb.quantity, self.comb.density));
    }

    /// The chord and the reference of the comb's quantity along the
    /// curves, where the comb on screen has measured them (the trace
    /// shares them rather than measuring them again).
    pub fn comb_reference(&self) -> Option<(ChordFrame, f64)> {
        self.comb_teeth.as_ref().filter(|_| self.comb_on && !self.curves.is_empty()).map(|t| (t.chord, t.reference))
    }

    /// The tolerance to draw from the data, in chords, `None` without a
    /// tolerance goal.
    pub fn set_tolerance(&mut self, tolerance: Option<f64>) {
        self.tolerance = tolerance;
    }

    /// The tolerance in the units of the data, as it is drawn.
    fn tolerance_length(&self) -> Option<f64> {
        self.tolerance.map(|t| self.frame.in_units(t))
    }

    /// Counts every change of the data or the curves.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Counts every change of the data points.
    pub fn data_stamp(&self) -> u64 {
        self.data_stamp
    }

    /// The data points.
    pub fn data(&self) -> &[Vec2] {
        &self.data
    }

    /// The curves on screen.
    pub fn curves(&self) -> &[BSpline] {
        &self.curves
    }

    /// The foot points of the data on the curves on screen.
    pub fn feet(&mut self) -> Option<&FootPoints> {
        self.ensure_feet()
    }

    /// Data point `i`'s place on the curve (its foot), or the point itself
    /// before a fit.
    pub fn point_of(&mut self, i: usize) -> Vec2 {
        let data = self.data.get(i).copied().unwrap_or_else(|| Vec2::new(0.0, 0.0));
        self.ensure_feet().and_then(|f| f.foot.get(i).copied()).unwrap_or(data)
    }

    /// Zooms the profile to a window `share` of the chord wide (of points
    /// without one, of their [`outline_size`]) round data point `i`'s place
    /// on the curve.
    pub fn show_place(&mut self, i: usize, share: f64) {
        let at = self.point_of(i);
        self.zoom_to(at, share * outline_size(&self.data));
    }

    /// Z: the view `share` of the autoscaled width, centred on data point
    /// `i`; the bounds it shows.
    pub fn zoom_on(&mut self, i: usize, share: f64) -> Option<PlotBounds> {
        let at = *self.data.get(i)?;
        // Never drawn, the data's own width.
        let home = self.view.home.map(|b| b.width()).filter(|w| *w > 0.0);
        let whole = self.view.autoscaled_width(&self.axes()).or(home).unwrap_or(1.0);
        Some(self.zoom_to(at, share * whole))
    }

    /// Shows a window `width` wide, as tall as the plot's shape makes it,
    /// with `at` in its middle, or under a floating notice in the middle of
    /// the part the notice leaves free; its bounds. A view asked for: kept
    /// as the user's.
    fn zoom_to(&mut self, at: Vec2, width: f64) -> PlotBounds {
        let frame = self.drawn.transform.map(|t| *t.frame()).filter(|f| f.width() > 0.0);
        let per_width = |points: f32| frame.map(|f| f64::from(points / f.width()));
        let height = width * frame.and_then(|f| per_width(f.height())).unwrap_or(0.3);
        let middle = at.y + width * per_width(self.view.clear_top).unwrap_or(0.0) / 2.0;
        let bounds = PlotBounds::from_min_max([at.x - width / 2.0, middle - height / 2.0], [at.x + width / 2.0, middle + height / 2.0]);
        self.put_back(Some(bounds));
        bounds
    }

    /// Not on screen, the sheet folded over it or a mix's invitation in its
    /// place: nothing of it is drawn, and its view stays known, for Z to put
    /// back.
    pub fn not_drawn(&mut self) {
        self.drawn = Drawn { transform: self.drawn.transform, ..Drawn::default() };
        (self.before, self.morph) = (None, None);
    }

    /// The view as it is, to put back: none while it follows the data.
    pub fn view_back(&self) -> Option<PlotBounds> {
        if self.view.follow {
            return None;
        }
        self.view.arrives_at(self.drawn.transform.map(|t| *t.bounds()))
    }

    /// Shows the view `back` ([`Self::view_back`] took it) as it is; none,
    /// the autoscaled one.
    pub fn put_back(&mut self, back: Option<PlotBounds>) {
        match back {
            None => self.view.autoscale(),
            Some(b) => {
                self.view.exact = Some(b);
                self.view.asked = true;
                self.view.follow = false;
                self.view.moved = true;
                self.view.glide = None;
            }
        }
    }

    /// The data points inside `bounds`.
    pub fn data_in(&self, bounds: &PlotBounds) -> Vec<usize> {
        let (min, max) = (bounds.min(), bounds.max());
        self.data.iter().enumerate().filter(|(_, q)| (min[0]..=max[0]).contains(&q.x) && (min[1]..=max[1]).contains(&q.y)).map(|(i, _)| i).collect()
    }

    /// The foot points of the data on the curve, measured once a fit.
    fn ensure_feet(&mut self) -> Option<&FootPoints> {
        if self.curves.is_empty() || self.data.len() < 2 {
            return None;
        }
        Some(self.feet.get_or_insert_with(|| foot_points(&self.data, &self.curves)))
    }

    /// Whether the deviation is drawn: chosen, and of a curve that has one.
    pub fn deviation_shown(&self) -> bool {
        self.deviation_on && !self.of_mix
    }

    /// Measures what the deviation needs, when it is shown.
    pub fn refresh_deviation(&mut self) {
        if self.deviation_on {
            self.ensure_feet();
        }
    }

    /// The largest distance of the data from the curve, once measured.
    fn largest_deviation(&self) -> Option<f64> {
        let feet = self.feet.as_ref()?;
        let largest = feet.distance.iter().fold(0.0f64, |m, d| m.max(d.abs()));
        (largest > 0.0).then_some(largest)
    }

    /// The deviation's reference at the automatic scale, in the units of
    /// the data: the tolerance of a largest-deviation goal, else the fit's
    /// largest deviation.
    fn deviation_reference(&self) -> Option<f64> {
        self.tolerance_length().or_else(|| self.largest_deviation()).filter(|r| r.is_finite() && *r > 0.0)
    }

    /// The points on each side (left, right, below, above) of data within
    /// `home` that the comb's teeth reach past it in the automatic view in
    /// `frame`, `top` points of whose top are a notice's. However long the
    /// teeth, they leave the airfoil at least half as large as it is
    /// without the comb.
    fn comb_room(&self, home: &PlotBounds, frame: Rect, top: f32) -> [f32; 4] {
        let Some(teeth) = self.comb_teeth.as_ref().filter(|_| self.comb_on) else { return [0.0; 4] };
        let inner = [frame.width(), frame.height() - top.max(0.0)].map(|room| f64::from((room - 2.0 * size::AUTOSCALE_MARGIN).max(1.0)));
        let (min, max) = (home.min(), home.max());
        // The least scale the view can have: half of the one without the
        // comb. Teeth of a length on screen reach the farthest past the
        // data there.
        let least = (0..2).map(|k| inner[k] / (max[k] - min[k])).fold(f64::INFINITY, f64::min) / 2.0;
        if !(least > 0.0 && least.is_finite()) {
            return [0.0; 4];
        }
        let length = tooth_length(teeth, &self.comb, least);
        let Some(tips) = bounds_of(teeth.sections.iter().flatten().map(|t| xy(&(t.base + t.normal * length(t.value).0)))) else { return [0.0; 4] };
        let [x, y] = [0, 1].map(|k| {
            let past = [min[k] - tips.min()[k], tips.max()[k] - max[k]].map(|v| v.max(0.0));
            let both = past[0] + past[1];
            // Teeth of a fixed scale grow with the view.
            let scale = if self.comb.auto { least } else { inner[k] / (max[k] - min[k] + both) };
            let share = ((inner[k] - (max[k] - min[k]) * least) / (both * scale)).min(1.0);
            past.map(|v| (v * scale * share) as f32)
        });
        [x[0], x[1], y[0], y[1]]
    }

    /// The key's line of the comb's scale, where the comb is drawn.
    fn comb_key(&self) -> Option<String> {
        let teeth = self.comb_teeth.as_ref().filter(|_| self.comb_on && !self.curves.is_empty())?;
        let law = if self.comb.law == CombLaw::Compressed { "compressed" } else { "linear" };
        let scale = if self.comb.auto { "automatic" } else { "fixed" };
        let args = [("law", law.into()), ("scale", scale.into()), ("height", number(self.comb.height, "g").into())];
        (teeth.reference > 0.0 || !self.comb.auto).then(|| crate::i18n::tf("plots-key-comb", &args))
    }

    /// `tip`, the tooltip of the comb's toggle, with the key's line of its
    /// scale under it where the profile had no free corner for the key.
    pub fn comb_tip(&self, tip: &str) -> String {
        self.tip_with(tip, self.comb_key())
    }

    /// [`Self::comb_tip`] of the deviation's toggle.
    pub fn deviation_tip(&self, tip: &str) -> String {
        self.tip_with(tip, self.deviation_key(!self.tolerance_line.is_empty()))
    }

    fn tip_with(&self, tip: &str, line: Option<String>) -> String {
        let left_out = !self.drawn.key.is_empty() && self.drawn.key_rect.is_none();
        line.filter(|_| left_out).map_or(tip.to_string(), |line| format!("{tip}\n{line}"))
    }

    /// The key's line of the deviation scale, where it is in use: the
    /// deviation is shown, or the tolerance line.
    fn deviation_key(&self, tolerance_drawn: bool) -> Option<String> {
        let shown = self.deviation_shown() && self.feet.is_some();
        if !(shown || tolerance_drawn) {
            return None;
        }
        use crate::i18n::tf;
        if !self.deviation_auto {
            return Some(tf("plots-key-deviation-times", &[("times", number(self.deviation_scale, "g").into())]));
        }
        match self.tolerance {
            Some(t) => Some(tf("plots-key-deviation-tolerance", &[("tolerance", number(t, "g").into())])),
            None => self.largest_deviation().map(|l| tf("plots-key-deviation-largest", &[("deviation", number(self.frame.per_chord(l), ".2e").into())])),
        }
    }

    /// The profile's axes, of equal scales.
    fn axes(&self) -> Axes<'static> {
        // x is x/c where the data are at unit chord and level (within
        // 5e-3, by their farthest point or as their designer placed them,
        // `ChordFrame::at_unit_chord`): the titles only, as every measure
        // is in the true chord.
        let unit = self.unit_chord;
        Axes {
            x_label: if unit { crate::i18n::s("plots-axis-xc") } else { crate::i18n::s("plots-axis-x") },
            y_label: if unit { crate::i18n::s("plots-axis-yc") } else { crate::i18n::s("plots-axis-y") },
            log_x: false,
            log_y: false,
            x_ticks: None,
            whole_x: false,
            y_ticks: None,
            whole_y: false,
            equal_aspect: true,
            marker_pad: 0.0,
            profile: true,
            key: &[],
        }
    }

    /// Draws the profile and records the pointer's target in `drawn`.
    pub fn show(&mut self, ui: &mut Ui, p: &Palette, motion_ms: u64, facts: &ProfileFacts) {
        let axes = self.axes();
        self.before = None;
        if let Some(morph) = &mut self.morph {
            // What is dragged (a mix's weights) the curve follows at once.
            let dragged = morph.start.is_none() && ui.input(|i| i.pointer.any_down());
            morph.at = if dragged { 1.0 } else { crate::motion::on_plot(ui.ctx(), &mut morph.start) };
        }
        self.morph = self.morph.take().filter(|m| m.at < 1.0);
        let mut view = std::mem::take(&mut self.view);
        view.clear_below = self.notice.map(|r| r.bottom() + size::CONTROL_GAP);
        let frame = profile_frame(ui.available_rect_before_wrap(), view.gutter_left);
        view.comb = self.comb_on.then_some(self.comb);
        view.comb_room = view.home.map_or([0.0; 4], |home| self.comb_room(&home, frame, view.clear_below.map_or(0.0, |y| y - frame.top())));
        let zoomed = !view.follow;
        let mut drawn = Drawn::default();
        let response = show_plot(ui, p, self.name, &mut view, &axes, motion_ms, |c| drawn = self.paint(c, p, facts, zoomed));
        self.view = view;
        self.tolerance_line = std::mem::take(&mut drawn.tolerance_line);
        // The chips are labels with a tooltip.
        for (i, (rect, text, tooltip, _)) in drawn.chips.iter().enumerate() {
            let chip = ui.interact(*rect, ui.make_persistent_id((self.name, "junction_chip", i)), egui::Sense::hover());
            chip.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
            chip.on_hover_text(tooltip);
        }
        drawn.id = Some(response.id);
        self.hover(ui, p, &response, facts, &mut drawn);
        self.drawn = drawn;
    }

    /// The layers, back to front (design language, Plot items: Drawing order).
    fn paint(&self, c: &Canvas, p: &Palette, facts: &ProfileFacts, zoomed: bool) -> Drawn {
        let scale = f64::from(c.transform.dpos_dvalue_x().abs() as f32).max(f64::MIN_POSITIVE);
        let mut drawn = Drawn { transform: Some(c.transform), scale, ..Drawn::default() };
        // A mix's outline stands in for data it does not have.
        let data: &[Vec2] = if self.compared_as_sources { &[] } else { &self.data };
        drawn.data = data.iter().map(|q| c.screen(xy(q)).unwrap_or(Pos2::new(f32::NAN, f32::NAN))).collect();
        let moving = self.moving();
        let outline = moving.as_ref().map_or(&self.sampled, |m| &m.points);
        drawn.curve = outline.iter().map(|s| s.iter().filter_map(|q| c.screen(xy(q))).collect()).collect();
        let thin = Line::Thin.width();
        // 1. The chord: a reference, never a toggle.
        let chord = if facts.on_curve_chord { Chord::of_curves(&self.curves) } else { self.frame.chord() };
        if let Some(chord) = chord {
            c.polyline([xy(&chord.leading), xy(&chord.trailing)], Stroke::new(Line::Chain.width(), p.rule), Line::Chain);
            drawn.layers.push("chord");
        }
        // 2. The comb: teeth in the section's tooth colour, the envelope in
        // the section's colour.
        if let Some(teeth) = self.comb_teeth.as_ref().filter(|_| self.comb_on) {
            let sections = moving.as_ref().map_or(&teeth.sections, |m| &m.teeth);
            drawn.clipped_teeth = paint_comb(c, p, sections, tooth_length(teeth, &self.comb, scale), scale);
            drawn.layers.push("comb");
        }
        // 3. Deviation: whiskers in pencil, and in alert, thicker with a
        // larger tip, beyond a tolerance the run missed. The side
        // is the tip: a dot for a point outside the curve, a ring for one
        // inside.
        let deviation_scale = if self.deviation_auto {
            self.deviation_reference().map(|r| f64::from(size::DEVIATION_REFERENCE) / scale / r)
        } else {
            Some(self.deviation_scale)
        };
        if let (true, Some(feet), Some(factor)) = (self.deviation_shown(), &self.feet, deviation_scale) {
            if let Some(d) = deviation(&self.data, feet, factor, self.tolerance_length().filter(|_| facts.missed)) {
                paint_deviation(c, p, &d);
                #[cfg(test)]
                { drawn.deviation = Some(d); }
                drawn.layers.push("deviation");
            }
        }
        // 4. The tolerance limit: a phantom line the reference length out
        // from the data.
        if let Some(t) = self.tolerance_length().filter(|_| self.deviation_shown()) {
            let reach = if self.deviation_auto { f64::from(size::DEVIATION_REFERENCE) / scale } else { t * self.deviation_scale };
            drawn.tolerance_line = tolerance_line(&self.data, reach);
            c.polyline(drawn.tolerance_line.iter().map(xy), Stroke::new(Line::Phantom.width(), p.pencil), Line::Phantom);
            drawn.layers.push("tolerance line");
        }
        // 5. Construction: the control polygon.
        for curve in self.curves.iter().filter(|_| self.show_polygon) {
            c.polyline(curve.control_points.iter().map(xy), Stroke::new(Line::Dashed.width(), p.edge), Line::Dashed);
            c.markers(curve.control_points.iter().map(xy), Marker::Square, size::CONTROL_SQUARE, p.sheet, Stroke::new(thin, p.pencil));
        }
        if self.show_polygon && !self.curves.is_empty() {
            drawn.layers.push("polygon");
        }
        // 6. Measured data: rings, so the curve shows through them; dots
        // where they stand too close for rings.
        drawn.dots = self.data_spacing * scale < f64::from(size::DOT_SPACING);
        if drawn.dots {
            c.markers(data.iter().map(xy), Marker::Circle, size::DATA_DOT, p.edge, Stroke::NONE);
        } else {
            c.markers(data.iter().map(xy), Marker::Circle, size::DATA_RING, p.sheet, Stroke::new(thin, p.edge));
        }
        if !data.is_empty() {
            drawn.layers.push("data");
        }
        // 7. Compared runs: thin phantom lines under the curve, in pencil
        // (ink while their row is under the pointer), each labelled at
        // its trailing edge.
        if self.show_compared && !self.compared.is_empty() {
            self.paint_compared(c, p, &mut drawn);
            drawn.layers.push("compared runs");
        }
        // 8. The curve; long-dashed while it is a step of a running fit,
        // or the last step of a cancelled one.
        let curve = if self.provisional { Line::LongDashed } else { Line::Thick };
        for section in outline {
            c.polyline(section.iter().map(xy), Stroke::new(p.curve_width(), p.ink), curve);
        }
        if !self.sampled.is_empty() {
            drawn.layers.push("curve");
        }
        // 9. Knots: ticks across the curve.
        // Drawn only while their toggle is on, whatever was measured.
        let knots = self.knots.iter().filter(|_| self.show_knots);
        c.ticks(knots.map(|(q, d)| (xy(q), xy(d))), size::KNOT_MARK, Stroke::new(Line::Medium.width(), p.pencil));
        if self.show_knots && !self.knots.is_empty() {
            drawn.layers.push("knots");
        }
        // 10. Junctions: an ink tick across the curve; the chip goes on
        // top of the marks below.
        drawn.chips = self.paint_junctions(c, p, facts, &drawn.data);
        if self.curves.len() > 1 {
            drawn.layers.push("junctions");
        }
        // 11. Derived, in their section's colour: the curvature extrema as
        // dots, the inflections (where the comb crosses the curve) as rings.
        for parity in (0..2).filter(|_| self.show_extrema) {
            let of = |found: &[(usize, Vec2)]| found.iter().filter(|(s, _)| s % 2 == parity).map(|(_, q)| xy(q)).collect::<Vec<_>>();
            let halo = Stroke::new(thin, p.sheet);
            c.dots(of(&self.extrema), size::EXTREMUM_DOT, p.section(parity), halo);
            c.markers(of(&self.inflections), Marker::Circle, size::INFLECTION_RING, p.sheet, Stroke::new(Line::Medium.width(), p.section(parity)));
        }
        if self.show_extrema && !(self.extrema.is_empty() && self.inflections.is_empty()) {
            drawn.layers.push("curvature points");
        }
        // 12. The worst point: a target, its callout on a miss.
        if let Some(worst) = &facts.worst {
            if let Some(at) = self.data.get(worst.index).and_then(|q| c.screen(xy(q))) {
                paint_target(&c.painter, p, at, worst.beyond);
                drawn.worst = Some(at);
                drawn.layers.push("worst point");
                if worst.beyond && c.frame().contains(at) {
                    self.callout(&c.painter, p, c.frame(), at, &worst.callout, &mut drawn);
                }
                // Zoomed with it out of view: a triangle at the plot
                // area's edge points to it.
                let frame = c.frame();
                if zoomed && !frame.contains(at) {
                    let color = if worst.beyond { p.alert } else { p.pencil };
                    drawn.worst_away = Some(paint_away(&c.painter, frame, at, color));
                }
            }
        }
        // 13. The points selected in the Points tab.
        let ring = Stroke::new(Line::Medium.width(), p.ink);
        c.markers(facts.selected_points.iter().filter_map(|&i| self.data.get(i)).map(xy), Marker::Circle, size::MARKED_RING, Color32::TRANSPARENT, ring);
        c.markers(facts.selected_controls.iter().map(xy), Marker::Square, size::MARKED_RING, Color32::TRANSPARENT, ring);
        if !(facts.selected_points.is_empty() && facts.selected_controls.is_empty()) {
            drawn.layers.push("selection");
        }
        // 14. The probe: an ink ring where it stands; pinned, a wider thin
        // one round it.
        if let Some(at) = self.probe.and_then(|q| c.screen(xy(&q))) {
            paint_ring(&c.painter, at, size::PROBE_RING, ring);
            if self.probe_pinned {
                paint_ring(&c.painter, at, size::PROBE_PIN_RING, Stroke::new(thin, p.ink));
            }
            drawn.probe = Some(at);
            drawn.layers.push("probe");
        }
        Self::paint_chips(c, p, &drawn.chips);
        // The key: a line for each scale in use.
        drawn.key.extend(self.comb_key());
        drawn.key.extend(self.deviation_key(!drawn.tolerance_line.is_empty()));
        drawn.key.extend(self.compared_note.as_ref().filter(|_| !self.compared.is_empty()).cloned());
        if !drawn.key.is_empty() {
            drawn.key_rect = self.paint_key(&c.painter, p, c.frame(), &drawn, zoomed);
        }
        drawn
    }

    /// The compared runs (layer 7): a thin phantom line each, under the
    /// curve, and its label ("run 9410") in Micro on a sheet halo 6 points
    /// past its trailing edge, or where it leaves the plot area at the
    /// right; labels that would overlap stand 13 apart, in the log's order
    /// from the top, and all of them inside the plot area.
    fn paint_compared(&self, c: &Canvas, p: &Palette, drawn: &mut Drawn) {
        let frame = c.frame();
        let font = egui::FontId::proportional(typeface::MICRO);
        let mut labels: Vec<(f32, f32, String, Color32)> = vec![];
        for (k, run) in self.compared.iter().enumerate() {
            let lit = self.compared_ink == Some(k);
            let color = match (lit, self.compared_as_sources) {
                (true, _) => p.ink,
                (false, false) => p.pencil,
                (false, true) => p.rule,
            };
            let stroke = Stroke::new(size::COMPARED_LINE, color);
            for section in &run.sampled {
                c.polyline(section.iter().map(xy), stroke, Line::Phantom);
            }
            let screen: Vec<Vec<Pos2>> = run.sampled.iter().map(|s| s.iter().filter_map(|q| c.screen(xy(q))).collect()).collect();
            // The trailing edge: the middle of the chain's two ends.
            let ends = (screen.first().and_then(|s| s.first()), screen.last().and_then(|s| s.last()));
            if let (Some(a), Some(b)) = ends {
                let te = Pos2::new(a.x.max(b.x), (a.y + b.y) / 2.0);
                let at = if frame.contains(te) {
                    Some((te.x + size::COMPARED_LABEL_OUT, te.y))
                } else {
                    // Where it leaves the plot area: its rightmost point in view.
                    screen.iter().flat_map(|s| inside(s, frame)).max_by(|a, b| a.x.total_cmp(&b.x)).map(|q| (q.x, q.y))
                };
                // A mix's sources are labelled only while lit.
                if let Some((x, y)) = at.filter(|_| lit || !self.compared_as_sources) {
                    labels.push((x, y, run.label.clone(), color));
                    drawn.compared_label_runs.push(k);
                }
            }
            drawn.compared.push(screen);
        }
        // A mix's lit source over the others, which may run along it.
        if let Some(run) = self.compared_ink.and_then(|k| self.compared.get(k)).filter(|_| self.compared_as_sources) {
            for section in &run.sampled {
                c.polyline(section.iter().map(xy), Stroke::new(size::COMPARED_LINE, p.ink), Line::Phantom);
            }
        }
        // Right of the trailing edge where they all fit there, apart by 13
        // about where they want to be; else (the autoscaled view leaves
        // the edge little room, or the curve leaves the plot area) stacked
        // 13 apart above where it ends, right-aligned to it, in the log's
        // order from the top; either way moved together into the plot area.
        let galleys: Vec<_> = labels.iter().map(|(_, _, text, color)| c.painter.layout_no_wrap(text.clone(), font.clone(), *color)).collect();
        let width = |g: &std::sync::Arc<egui::Galley>| crate::widgets::halo_size(g).x;
        let fits = labels.iter().zip(&galleys).all(|((x, ..), g)| x + width(g) <= frame.right() - 1.0);
        let half = galleys.iter().map(|g| g.size().y / 2.0).fold(0.0f32, f32::max);
        let n = labels.len();
        let mut places: Vec<(f32, f32, bool)> = vec![];
        if fits {
            let wanted: Vec<f32> = labels.iter().map(|l| l.1).collect();
            let mut ys = wanted.clone();
            for k in 1..ys.len() {
                ys[k] = ys[k].max(ys[k - 1] + size::COMPARED_LABEL_STACK);
            }
            let shift = if n > 0 { (wanted.iter().sum::<f32>() - ys.iter().sum::<f32>()) / n as f32 } else { 0.0 };
            places = labels.iter().zip(ys).map(|(l, y)| (l.0, y + shift, false)).collect();
        } else if n > 0 {
            let end = labels.iter().map(|l| l.0 - size::COMPARED_LABEL_OUT).fold(f32::INFINITY, f32::min).min(frame.right() - 1.0);
            // Clear of what is in view of every curve and point under them.
            let widest = galleys.iter().map(width).fold(0.0f32, f32::max);
            let under = Rect::from_x_y_ranges((end - widest)..=end, frame.y_range());
            let lines = drawn.curve.iter().chain(drawn.compared.iter().flatten()).flat_map(|line| inside(line, under));
            let points = drawn.data.iter().copied().filter(|q| under.contains(*q));
            let top = lines.chain(points).map(|q| q.y).fold(f32::INFINITY, f32::min);
            let base = (labels.iter().map(|l| l.1).fold(f32::INFINITY, f32::min) - size::COMPARED_LABEL_STACK).min(top - half - 2.0);
            places = (0..n).map(|k| (end, base - size::COMPARED_LABEL_STACK * (n - 1 - k) as f32, true)).collect();
        }
        let (first, last) = (places.first().map_or(0.0, |q| q.1), places.last().map_or(0.0, |q| q.1));
        let into = (frame.bottom() - 1.0 - half - last).min(0.0).max(frame.top() + 1.0 + half - first);
        for (((_, _, text, _), galley), (x, y, right_aligned)) in labels.into_iter().zip(galleys).zip(places) {
            let left = if right_aligned { (x - width(&galley)).max(frame.left() + 1.0) } else { x };
            let rect = crate::widgets::halo_label(&c.painter, p, Pos2::new(left, y + into - galley.size().y / 2.0), galley);
            drawn.compared_labels.push((rect, text));
        }
    }

    /// The junctions of a chain of more than one section: an ink tick
    /// across the curve at each, and its chip out along the normal, slid
    /// along the curve (by up to 24) until it covers no data point and is
    /// clear of the autoscale button and the zoom readout.
    fn paint_junctions(&self, c: &Canvas, p: &Palette, facts: &ProfileFacts, data: &[Pos2]) -> Vec<(Rect, String, String, bool)> {
        let mut chips = Vec::new();
        if self.curves.len() < 2 {
            return chips;
        }
        let out_sign = orientation(&self.data);
        for k in 0..self.curves.len() - 1 {
            let (before, after) = (&self.curves[k], &self.curves[k + 1]);
            let at = before.point(1.0);
            let Some(a) = c.screen(xy(&at)) else { continue };
            let outward = right_normal(before.derivative(1.0, 1)) * out_sign;
            if outward == Vec2::zeros() {
                continue;
            }
            let reach = c.transform.bounds().width().abs() * 1e-3;
            let Some(b) = c.screen(xy(&(at + outward * reach))) else { continue };
            let normal = (b - a).normalized();
            let half = normal * (size::JUNCTION_TICK / 2.0);
            c.painter.line_segment([a - half, a + half], Stroke::new(Line::Thick.width(), p.ink));
            // A junction out of view has no chip.
            if !c.frame().contains(a) {
                continue;
            }
            let Some(JunctionChip { text, tip: tooltip, caution }) = facts.junctions.get(k).filter(|j| !j.text.is_empty()) else { continue };
            let font = egui::FontId::proportional(typeface::MICRO);
            let galley = c.painter.layout_no_wrap(text.clone(), font, p.ink);
            let chip_size = EVec2::new(crate::widgets::plot_chip_width(&galley), size::CHIP_HEIGHT);
            // The curve on screen on both sides of the junction, from it.
            let path = |curve: &BSpline, from_end: bool| -> Vec<Pos2> {
                let mut u = linspace(0.0, 1.0, 200);
                if from_end {
                    u.reverse();
                }
                u.iter().filter_map(|&t| c.screen(xy(&curve.point(t)))).collect()
            };
            let (back, ahead) = (path(before, true), path(after, false));
            // Out along the normal, slid along the curve until it is clear
            // of the data points and the plot's corner; where the outside has no room in the frame (the
            // nose at its left edge), inside the outline; else pushed into
            // the frame.
            let inside = c.frame().shrink(size::CONTROL_GAP);
            // The normal where the chip has slid to, on the junction's side
            // of the curve.
            let tangent = |along: &[Pos2], distance: f32, forward: bool| -> Option<EVec2> {
                let (q, r) = (walk(along, distance)?, walk(along, distance + 1.0)?);
                let t = (r - q).normalized();
                (t.length() > 0.5).then_some(if forward { t } else { -t })
            };
            let turn = tangent(&ahead, 0.0, true).map_or(1.0, |t| EVec2::new(-t.y, t.x).dot(normal).signum());
            let place = |offset: f32, side: f32| -> Rect {
                let (along, distance) = if offset < 0.0 { (&back, -offset) } else { (&ahead, offset) };
                let q = walk(along, distance).unwrap_or(a);
                let n = tangent(along, distance, offset >= 0.0).map_or(normal, |t| EVec2::new(-t.y, t.x) * turn);
                let extent = 0.5 * (n.x.abs() * chip_size.x + n.y.abs() * chip_size.y);
                Rect::from_center_size(q + n * (side * size::CHIP_OUT.max(extent + size::JUNCTION_TICK / 2.0 + 2.0)), chip_size)
            };
            let into_frame = |rect: Rect| {
                let shift = EVec2::new(
                    (inside.left() - rect.left()).max(0.0) + (inside.right() - rect.right()).min(0.0),
                    (inside.top() - rect.top()).max(0.0) + (inside.bottom() - rect.bottom()).min(0.0),
                );
                rect.translate(shift)
            };
            let clear = |r: &Rect| !r.intersects(c.corner) && !data.iter().any(|q| r.expand(size::DATA_RING / 2.0).contains(*q));
            let step = size::CHIP_SLIDE / 4.0;
            let slide = |reach: i32| -> Vec<f32> { (0..=reach).flat_map(|i| [i as f32 * step, -(i as f32) * step]).collect() };
            let offsets = slide(4);
            let fits = |r: &Rect| inside.contains_rect(*r) && clear(r);
            // Pushed into the frame, the chip may need to slide farther
            // than 24 to clear the points crowding an edge.
            let rect = offsets
                .iter()
                .map(|&o| place(o, 1.0))
                .find(fits)
                .or_else(|| offsets.iter().map(|&o| place(o, -1.0)).find(fits))
                .or_else(|| slide(12).iter().map(|&o| into_frame(place(o, 1.0))).find(clear))
                .unwrap_or_else(|| into_frame(place(0.0, 1.0)));
            chips.push((rect, text.clone(), tooltip.clone(), *caution));
        }
        chips
    }

    /// The junction chips, on top of the marks: Micro ink on the sheet
    /// with a rule border, alert where a jump contradicts the continuity
    /// fitted.
    fn paint_chips(c: &Canvas, p: &Palette, chips: &[(Rect, String, String, bool)]) {
        for (rect, text, _, caution) in chips {
            let galley = c.painter.layout_no_wrap(text.clone(), egui::FontId::proportional(typeface::MICRO), p.ink);
            crate::widgets::plot_chip(&c.painter, p, *rect, galley, *caution);
        }
    }

    /// The callout of the worst point at `target`, a place in `frame`:
    /// Micro ink on a sheet halo with a 1-point leader to the target's
    /// ring, beside it or over or under it by a multiple of the ring's
    /// clearance, the nearest first, at its right, its left or its middle,
    /// all as far as the frame has room: the place [`Drawn::clearest`]
    /// finds. `drawn` keeps where it stands.
    fn callout(&self, painter: &egui::Painter, p: &Palette, frame: Rect, target: Pos2, text: &str, drawn: &mut Drawn) {
        let galley = painter.layout_no_wrap(text.to_string(), egui::FontId::proportional(typeface::MICRO), p.ink);
        let box_size = crate::widgets::halo_size(&galley);
        let off = size::WORST_RING / 2.0 + size::WORST_TICK + size::LABEL_GAP;
        // Over it (`down` below 0), beside it (0) or under it.
        let place = |across: f32, down: f32| {
            let half = box_size / 2.0;
            let x = (target.x + across * (off + half.x)).min(frame.right() - half.x).max(frame.left() + half.x);
            Rect::from_center_size(Pos2::new(x, target.y + down * off + down.clamp(-1.0, 1.0) * half.y), box_size)
        };
        let mut places: Vec<Rect> = (0..=(frame.height() / off) as i32)
            .flat_map(|step| [-step, step])
            .flat_map(|down| [1.0, -1.0, 0.0].map(|across| place(across, down as f32)))
            .filter(|r| frame.contains_rect(*r) && r.distance_to_pos(target) > size::WORST_RING / 2.0 + size::WORST_TICK)
            .collect();
        if places.is_empty() {
            // A frame too small for it.
            places.push(place(1.0, -1.0));
        }
        let Some((i, _)) = drawn.clearest(&places, self.notice) else { return };
        let rect = places[i];
        let near = rect.clamp(target);
        let ring = target + (near - target).normalized() * (size::WORST_RING / 2.0);
        painter.line_segment([ring, near], Stroke::new(Line::Thin.width(), p.pencil));
        crate::widgets::halo_label(painter, p, rect.min, galley);
        drawn.callout = Some((rect, text.to_string()));
    }

    /// The key: its lines in Micro pencil on a sheet halo, in the first
    /// corner of the frame (from the top right) with nothing of the curve,
    /// the data, the other labels or a floating notice under it, nor the
    /// autoscale icon while zoomed. Where it stands; none, and nothing
    /// drawn, with no corner free: the toggles say its lines then
    /// ([`Self::comb_tip`]).
    fn paint_key(&self, painter: &egui::Painter, p: &Palette, frame: Rect, drawn: &Drawn, zoomed: bool) -> Option<Rect> {
        // Right-aligned in a right corner, left-aligned in a left one.
        let lines = |align: egui::Align| {
            let format = egui::TextFormat { line_height: Some(typeface::MICRO_LINE), ..egui::TextFormat::simple(egui::FontId::proportional(typeface::MICRO), p.pencil) };
            painter.layout_job(egui::text::LayoutJob { halign: align, ..egui::text::LayoutJob::single_section(drawn.key.join("\n"), format) })
        };
        let left = lines(egui::Align::LEFT);
        let size = crate::widgets::halo_size(&left);
        let inset = frame.shrink(size::CONTROL_GAP);
        let corners = [
            Rect::from_min_size(Pos2::new(inset.right() - size.x, inset.top()), size),
            Rect::from_min_size(inset.left_top(), size),
            Rect::from_min_size(inset.right_bottom() - size, size),
            Rect::from_min_size(Pos2::new(inset.left(), inset.bottom() - size.y), size),
        ];
        let corners = if zoomed { &corners[..3] } else { &corners[..] };
        let (i, _) = drawn.clearest(corners, self.notice).filter(|(_, under)| *under == 0.0)?;
        let rect = corners[i];
        let galley = if rect.center().x > frame.center().x { lines(egui::Align::RIGHT) } else { left };
        Some(crate::widgets::halo_label(painter, p, rect.min, galley))
    }

    /// The hover: of the marks within their reach the nearest wins (a ring
    /// or a point measured from its edge), and
    /// marks within `HOVER_TIE` of each other are one place, taken in this
    /// order: the worst point's target (its callout; a click zooms there,
    /// as Z), a data point (its readout; a click selects it), the curve
    /// (the probe; a click pins it), a compared run's line or label (its
    /// tooltip; a click shows it).
    fn hover(&mut self, ui: &mut Ui, p: &Palette, response: &Response, facts: &ProfileFacts, drawn: &mut Drawn) {
        let Some(at) = pointed_at(response) else { return };
        let Some(transform) = drawn.transform else { return };
        let frame = *transform.frame();
        let painter = ui.painter_at(frame);
        // A blank click clears the shared point; specialized marks below
        // keep their own actions. Drags never count as clicks.
        drawn.probe_clicked = response.clicked() && frame.contains(at);
        // The triangle that points to the worst point out of view: a click
        // goes there.
        if drawn.worst_away.is_some_and(|r| r.contains(at)) {
            drawn.probe_clicked = false;
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            drawn.worst_clicked = response.clicked();
            response.clone().on_hover_text_at_pointer(crate::i18n::s("plot-worst-offscreen-tip"));
            return;
        }
        #[derive(Clone, Copy, PartialEq)]
        enum Mark {
            Worst,
            Data(usize),
            Curve(Pos2),
            Compared(usize),
        }
        let mut marks: Vec<(Mark, f32)> = Vec::new();
        // The target is a ring: inside it the pointer is on it.
        if let (Some(_), Some(target)) = (&facts.worst, drawn.worst) {
            let d = target.distance(at);
            if d <= size::WORST_REACH {
                marks.push((Mark::Worst, (d - size::WORST_RING / 2.0).max(0.0)));
            }
        }
        // A data point is a mark with a body too (its ring): it lies on the
        // curve, so measured from its centre the curve would always be
        // nearer and the point out of reach unless hit dead centre.
        let data = drawn.data.iter().enumerate().map(|(i, q)| (i, q.distance(at))).filter(|(_, d)| *d <= size::HOVER_POINT);
        if let Some((i, d)) = data.min_by(|a, b| a.1.total_cmp(&b.1)) {
            marks.push((Mark::Data(i), (d - size::DATA_RING / 2.0).max(0.0)));
        }
        let mut curve: Option<(f32, Pos2)> = None;
        for section in &drawn.curve {
            for w in section.windows(2) {
                let q = nearest_on_segment(at, w[0], w[1]);
                let distance = q.distance(at);
                if distance <= size::HOVER_CURVE && curve.is_none_or(|(b, _)| distance < b) {
                    curve = Some((distance, q));
                }
            }
        }
        if let Some((d, q)) = curve {
            marks.push((Mark::Curve(q), d));
        }
        // A compared run's label holds the pointer; else its line within
        // reach.
        let reach = |line: &Vec<Vec<Pos2>>| -> f32 {
            line.iter().flat_map(|s| s.windows(2)).map(|w| nearest_on_segment(at, w[0], w[1]).distance(at)).fold(f32::INFINITY, f32::min)
        };
        let label = drawn.compared_labels.iter().position(|(r, _)| r.contains(at)).and_then(|i| drawn.compared_label_runs.get(i).copied()).filter(|k| *k < self.compared.len());
        let near = drawn.compared.iter().enumerate().map(|(k, l)| (k, reach(l))).filter(|(k, d)| *d <= size::HOVER_POINT && *k < self.compared.len());
        if let Some((k, d)) = near.min_by(|a, b| a.1.total_cmp(&b.1)) {
            marks.push((Mark::Compared(k), d));
        }
        // The nearest, and of those as near (within the tie) the first;
        // the text of a compared run's label is that run's.
        let nearest = marks.iter().map(|m| m.1).fold(f32::INFINITY, f32::min);
        let first = marks.iter().find(|m| m.1 <= nearest + size::HOVER_TIE).map(|m| m.0);
        let Some(mark) = label.map(Mark::Compared).or(first) else { return };
        match mark {
            Mark::Worst => {
                drawn.probe_clicked = false;
                let (Some(worst), Some(target)) = (&facts.worst, drawn.worst) else { return };
                // Its callout, where it is not always shown.
                if !worst.beyond {
                    self.callout(&painter, p, frame, target, &worst.callout, drawn);
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                drawn.worst_clicked = response.clicked();
                response.clone().on_hover_text_at_pointer(crate::i18n::s("plot-worst-tip"));
            }
            Mark::Data(i) => {
                drawn.probe_hover = Some(i);
                let q = self.data[i];
                let (point, x, y) = ((i + 1).to_string(), fixed(q.x, facts.decimals), fixed(q.y, facts.decimals));
                let out_sign = orientation(&self.data);
                let feet = if self.of_mix { None } else { self.ensure_feet() };
                let text = match feet {
                    // Measured in the units of the points, named in chords.
                    Some(feet) => {
                        let distance = feet.distance[i];
                        let d = resolved_deviation(self.frame.per_chord(distance * out_sign));
                        let side = if d > 0.0 { "outside" } else if d < 0.0 { "inside" } else { "on" };
                        let deviation = jump_text(d.abs(), ".2e");
                        let args = [("point", point.into()), ("x", x.into()), ("y", y.into()), ("deviation", deviation.into()), ("side", side.into())];
                        crate::i18n::tf("plots-point-readout-deviation", &args)
                    }
                    None => crate::i18n::tf("plots-point-readout", &[("point", point.into()), ("x", x.into()), ("y", y.into())]),
                };
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                // One line, however long: the tooltip's width would break it.
                let line = text.clone();
                response.clone().on_hover_ui_at_pointer(|ui| {
                    ui.add(egui::Label::new(line).extend());
                });
                drawn.hover = Some(text);
            }
            Mark::Compared(k) => {
                drawn.probe_clicked = false;
                drawn.compared_hover = Some(k);
                // A mix's source is no run to show: no click to offer.
                if !self.compared_as_sources {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    drawn.compared_clicked = Some(k).filter(|_| response.clicked());
                }
                let tip = self.compared[k].tooltip.clone();
                response.clone().on_hover_text_at_pointer(tip);
                // Its line in ink over the rest while hovered.
                for section in &drawn.compared[k] {
                    Line::Phantom.draw(&painter, section, Stroke::new(size::COMPARED_LINE, p.ink));
                }
            }
            // The probe stands at the data point whose foot is nearest
            // there, and a click pins it.
            Mark::Curve(q) => {
                let on_screen = |v: &Vec2| transform.position_from_point(&PlotPoint::new(v.x, v.y));
                let nearest = self.ensure_feet().and_then(|feet| {
                    feet.foot.iter().enumerate().min_by(|a, b| on_screen(a.1).distance(q).total_cmp(&on_screen(b.1).distance(q))).map(|(i, _)| i)
                });
                match nearest {
                    Some(i) => {
                        drawn.probe_hover = Some(i);
                    }
                    None => {
                        paint_ring(&painter, q, size::PROBE_RING, Stroke::new(Line::Medium.width(), p.ink));
                    }
                }
            }
        }
    }
}

/// A 7-point triangle just inside `frame`'s edge, pointing to `target`
/// outside it; the rectangle it covers.
fn paint_away(painter: &egui::Painter, frame: Rect, target: Pos2, color: Color32) -> Rect {
    let side = size::AWAY_TRIANGLE;
    // In a frame too small for the inset, its middle on that axis (a
    // clamp to an inverted range panics).
    let inner = frame.shrink(side);
    let within = |v: f32, lo: f32, hi: f32| if lo <= hi { v.clamp(lo, hi) } else { (lo + hi) / 2.0 };
    let tip = Pos2::new(within(target.x, inner.left(), inner.right()), within(target.y, inner.top(), inner.bottom()));
    let d = (target - tip).normalized();
    let d = if d.length() > 0.5 { d } else { EVec2::X };
    let across = EVec2::new(-d.y, d.x) * (side / 2.0);
    let base = tip - d * side;
    painter.add(egui::Shape::convex_polygon(vec![tip, base + across, base - across], color, Stroke::NONE));
    Rect::from_center_size(tip - d * (side / 2.0), EVec2::splat(side + 4.0))
}

/// The point `distance` along a polyline from its start (its end where
/// it is shorter).
fn walk(path: &[Pos2], distance: f32) -> Option<Pos2> {
    let mut left = distance;
    for w in path.windows(2) {
        let length = w[0].distance(w[1]);
        if length >= left && length > 0.0 {
            return Some(w[0] + (w[1] - w[0]) * (left / length));
        }
        left -= length;
    }
    path.last().copied()
}

/// How the comb's teeth are scaled: the data units a unit of the law's
/// length takes, and the law's reference. At the automatic scale the
/// reference is the run's median, drawn 8 points long. At the fixed scale
/// a tooth is `height` chords for each unit of the quantity, on the airfoil
/// scaled to a unit chord, and the compressed law's reference is fixed at
/// 1 there too (true to the quantity below 1, its logarithm above), so one
/// value draws one length in every run.
fn comb_scale(teeth: &CombTeeth, settings: &CombSettings, scale: f64) -> (f64, f64) {
    if !settings.auto {
        return (teeth.chord.length * settings.height, 1.0);
    }
    let reference = teeth.reference;
    let unit = settings.law.length(reference, reference);
    (if unit > 0.0 { f64::from(size::COMB_MEDIAN) / scale / unit } else { 0.0 }, reference)
}

/// The length a tooth of a value is drawn, in the units of the data, at
/// `scale` points a unit, and whether it is cut there: in the linear law at
/// the automatic scale at the clip.
fn tooth_length(teeth: &CombTeeth, settings: &CombSettings, scale: f64) -> impl Fn(f64) -> (f64, bool) {
    let law = settings.law;
    let (factor, reference) = comb_scale(teeth, settings, scale);
    let clip = if settings.auto && law == CombLaw::Linear { f64::from(size::COMB_CLIP) / scale } else { f64::INFINITY };
    move |value| {
        let length = factor * law.length(value, reference);
        (length.clamp(-clip, clip), length.abs() > clip)
    }
}

/// The comb: teeth along the normal at the law and scale chosen; in the
/// linear law at the automatic scale a tooth longer than the clip ends
/// open, a gap before a short cap, and the envelope breaks there. The
/// number of teeth cut.
fn paint_comb(c: &Canvas, p: &Palette, sections: &[Vec<Tooth>], length_of: impl Fn(f64) -> (f64, bool), scale: f64) -> usize {
    let gap = f64::from(size::COMB_CLIP_GAP) / scale;
    let cap = f64::from(size::COMB_CAP) / scale / 2.0;
    let mut cut = 0;
    for (s, section) in sections.iter().enumerate() {
        let mut lines: Vec<[Vec2; 2]> = Vec::with_capacity(section.len());
        let mut caps: Vec<[Vec2; 2]> = Vec::new();
        let mut envelopes: Vec<Vec<[f64; 2]>> = vec![vec![]];
        for t in section {
            let (length, clipped) = length_of(t.value);
            let tip = t.base + t.normal * length;
            if clipped {
                lines.push([t.base, tip - t.normal * (length.signum() * gap)]);
                let across = Vec2::new(-t.normal.y, t.normal.x) * cap;
                caps.push([tip - across, tip + across]);
                if envelopes.last().is_some_and(|e| !e.is_empty()) {
                    envelopes.push(vec![]);
                }
                cut += 1;
            } else {
                lines.push([t.base, tip]);
                if let Some(e) = envelopes.last_mut() {
                    e.push(xy(&tip));
                }
            }
        }
        c.segments(&lines, Stroke::new(Line::Thin.width(), p.tooth(s)));
        c.segments(&caps, Stroke::new(Line::Medium.width(), p.section(s)));
        for envelope in envelopes.iter().filter(|e| e.len() > 1) {
            c.polyline(envelope.iter().copied(), Stroke::new(Line::Medium.width(), p.section(s)), Line::Medium);
        }
    }
    cut
}

/// The deviation's whiskers, envelopes and tips; the misses in alert.
fn paint_deviation(c: &Canvas, p: &Palette, d: &Deviation) {
    let thin = Stroke::new(Line::Thin.width(), p.pencil);
    for Strokes { teeth, envelopes } in &d.strokes {
        c.segments(teeth, thin);
        for env in envelopes {
            c.polyline(env.iter().map(xy), thin, Line::Thin);
        }
    }
    let tips = |side: usize, points: &[Vec2], grow: f32, color: Color32, pen: f32| {
        if side == OUTSIDE {
            c.markers(points.iter().map(xy), Marker::Circle, size::TIP_DOT + grow, color, Stroke::NONE);
        } else {
            c.markers(points.iter().map(xy), Marker::Circle, size::TIP_RING + grow, p.sheet, Stroke::new(pen, color));
        }
    };
    for side in [INSIDE, OUTSIDE] {
        tips(side, &d.dots[side], 0.0, p.pencil, Line::Thin.width());
    }
    for side in [INSIDE, OUTSIDE] {
        c.segments(&d.beyond[side], Stroke::new(Line::Thick.width(), p.alert));
    }
    for side in [INSIDE, OUTSIDE] {
        let ends: Vec<Vec2> = d.beyond[side].iter().map(|w| w[1]).collect();
        tips(side, &ends, 2.0, p.alert, Line::Medium.width());
    }
}

/// A ring round `at`, its line centred on `diameter`, as
/// [`Canvas::markers`] draws one: egui draws the pen outside the radius.
fn paint_ring(painter: &egui::Painter, at: Pos2, diameter: f32, stroke: Stroke) {
    painter.circle_stroke(at, diameter / 2.0 - stroke.width / 2.0, stroke);
}

/// The worst point's target: an 11-point ring with four 4-point ticks
/// out from it, in pencil, or in alert beyond the tolerance.
fn paint_target(painter: &egui::Painter, p: &Palette, at: Pos2, beyond: bool) {
    let color = if beyond { p.alert } else { p.pencil };
    let stroke = Stroke::new(Line::Medium.width(), color);
    let r = size::WORST_RING / 2.0;
    paint_ring(painter, at, size::WORST_RING, stroke);
    for d in [EVec2::X, -EVec2::X, EVec2::Y, -EVec2::Y] {
        painter.line_segment([at + d * r, at + d * (r + size::WORST_TICK)], stroke);
    }
}

/// A legend swatch: what a toggle of the legend strip draws, 16 x 12. On,
/// in its colours; off, a grey outline (in the disabled grey where the
/// toggle is disabled).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swatch {
    Curve,
    Polygon,
    Knots,
    Comb,
    Points,
    /// `missed`: the run shown misses its tolerance.
    Deviation { missed: bool },
    Sources,
}

/// How a swatch is drawn: in colour or as a grey outline, and the fill of
/// the toggle it stands on, which its hollow marks are filled with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwatchLook {
    pub on: bool,
    pub grey: Color32,
    pub ground: Color32,
}

impl Swatch {
    /// Paints the swatch centred at `center`.
    pub fn paint(self, painter: &egui::Painter, p: &Palette, center: Pos2, look: SwatchLook) {
        let [w, h] = size::SWATCH;
        let r = Rect::from_center_size(center, EVec2::new(w, h));
        let SwatchLook { on, grey, ground } = look;
        let pick = |c: Color32| if on { c } else { grey };
        let at = |x: f32, y: f32| Pos2::new(r.left() + x, r.top() + y);
        let arc = |lift: f32| (0..=12).map(|i| {
            let t = i as f32 / 12.0;
            at(1.0 + 14.0 * t, h - 2.0 - lift * (std::f32::consts::PI * t).sin())
        }).collect::<Vec<_>>();
        let thin = Line::Thin.width();
        match self {
            Swatch::Curve => {
                painter.add(egui::Shape::line(arc(7.0), Stroke::new(Line::Thick.width(), pick(p.ink))));
            }
            Swatch::Polygon => {
                let (a, b) = (at(3.0, 9.0), at(13.0, 3.0));
                Line::Dashed.draw(painter, &[a, b], Stroke::new(thin, pick(p.edge)));
                for q in [a, b] {
                    painter.rect(Rect::from_center_size(q, EVec2::splat(4.0)), 0.0, ground, Stroke::new(thin, pick(p.pencil)), egui::StrokeKind::Middle);
                }
            }
            Swatch::Knots => {
                painter.line_segment([at(0.0, 6.0), at(16.0, 6.0)], Stroke::new(thin, pick(p.ink)));
                for x in [5.0, 11.0] {
                    painter.line_segment([at(x, 2.5), at(x, 9.5)], Stroke::new(Line::Medium.width(), pick(p.pencil)));
                }
            }
            Swatch::Comb => {
                painter.line_segment([at(0.0, h - 1.0), at(16.0, h - 1.0)], Stroke::new(thin, pick(p.ink)));
                let tips: Vec<Pos2> = (0..5).map(|i| at(1.5 + 3.25 * i as f32, h - 1.0 - (10.0 - 2.0 * i as f32))).collect();
                for (i, tip) in tips.iter().enumerate() {
                    let side = usize::from(i >= 3);
                    painter.line_segment([Pos2::new(tip.x, r.bottom() - 1.0), *tip], Stroke::new(thin, pick(p.tooth(side))));
                }
                painter.add(egui::Shape::line(tips[..3].to_vec(), Stroke::new(Line::Medium.width(), pick(p.section(0)))));
                painter.add(egui::Shape::line(tips[2..].to_vec(), Stroke::new(Line::Medium.width(), pick(p.section(1)))));
            }
            Swatch::Points => {
                if on {
                    painter.circle_filled(at(4.5, 6.0), size::EXTREMUM_DOT / 2.0, p.section(0));
                } else {
                    painter.circle_stroke(at(4.5, 6.0), size::EXTREMUM_DOT / 2.0 - thin / 2.0, Stroke::new(thin, grey));
                }
                painter.circle_stroke(at(11.5, 6.0), size::INFLECTION_RING / 2.0 - 0.75, Stroke::new(Line::Medium.width(), pick(p.section(1))));
            }
            Swatch::Sources => {
                for lift in [8.0, 3.0] {
                    Line::Phantom.draw(painter, &arc(lift), Stroke::new(thin, pick(p.pencil)));
                }
            }
            Swatch::Deviation { missed } => {
                let base = arc(2.0);
                painter.add(egui::Shape::line(base.clone(), Stroke::new(Line::Medium.width(), pick(p.ink))));
                for (k, (x, length)) in [(3.0f32, 4.0f32), (8.0, 6.0), (13.0, 9.0)].into_iter().enumerate() {
                    let foot = base[((x - 1.0) / 14.0 * 12.0).round() as usize];
                    let tip = Pos2::new(foot.x, foot.y - length);
                    let miss = missed && on && k == 2;
                    let color = pick(if miss { p.alert } else { p.pencil });
                    painter.line_segment([foot, tip], Stroke::new(if miss { Line::Thick.width() } else { thin }, color));
                    if k == 1 || !on {
                        // Filled, so that the whisker ends at its ring.
                        painter.circle(tip, size::TIP_RING / 2.0 - thin / 2.0, ground, Stroke::new(thin, color));
                    } else {
                        painter.circle_filled(tip, size::TIP_DOT / 2.0 + if miss { 0.5 } else { 0.0 }, color);
                    }
                }
            }
        }
    }
}

/// `text` in the middle of `rect`, wrapped `margin` inside it, every line
/// centred, and named for a screen reader (and the tests) where it is in
/// view. Nothing where its lines do not all stand in `clip`: no letters are
/// cut through.
pub fn centred_hint(ui: &Ui, rect: Rect, clip: Rect, text: &str, color: Color32, margin: f32) {
    let painter = ui.painter_at(clip);
    let font = egui::FontId::proportional(typeface::BASE);
    let mut job = egui::text::LayoutJob::simple(text.to_string(), font, color, (rect.width() - 2.0 * margin).max(60.0));
    job.halign = egui::Align::Center;
    let galley = painter.layout_job(job);
    let at = Rect::from_center_size(rect.center(), galley.size());
    if at.top() < clip.top() || at.bottom() > clip.bottom() {
        return;
    }
    // With centred lines the galley's x origin is its middle.
    painter.galley(at.center_top(), galley, color);
    let shown = at.intersect(painter.clip_rect());
    if shown.is_positive() {
        // By its place: two channels of the trace can say the same.
        let id = ui.scope_id().with(("hint", at.top() as i32));
        ui.interact(shown, id, egui::Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    }
}

/// The convergence plot.
#[derive(Default)]
pub struct LossPlot {
    pub view: View,
    /// 0: evaluations, 1: time.
    pub x_axis: usize,
    /// 0: none, 1: x only, 2: y only, 3: both.
    pub log_mode: usize,
    data: Vec<(usize, f64, f64)>,
}

/// Points of a trace, at most this many.
const MAX_PLOT_POINTS: usize = 100_000;

impl LossPlot {
    pub fn new() -> Self {
        // It stands in the report's page, which scrolls: the wheel scrolls
        // the page, Ctrl+wheel zooms the chart.
        LossPlot { log_mode: 2, view: View { in_page: true, ..Default::default() }, ..Default::default() }
    }

    pub fn reset(&mut self) {
        self.data.clear();
        self.view.reset();
    }

    /// `(evaluation, seconds, error)` records; errors floored at 1e-12. A
    /// view the user zoomed or panned is of the history it shows: it stays
    /// while that one goes on (a running fit's), and another one is fitted.
    pub fn set_data(&mut self, data: Vec<(usize, f64, f64)>) {
        let data: Vec<_> = data.into_iter().map(|(i, t, e)| (i, t, e.max(1e-12))).collect();
        if !data.starts_with(&self.data) {
            self.view.reset();
        }
        self.data = data;
    }

    /// How many records it holds.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// Whether it holds no record.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    fn points(&self) -> Vec<[f64; 2]> {
        let n = self.data.len();
        let shown = n.min(MAX_PLOT_POINTS);
        let mut idx: Vec<usize> = linspace(0.0, n.saturating_sub(1) as f64, shown).iter().map(|v| v.round() as usize).collect();
        idx.dedup();
        idx.iter()
            .map(|&i| {
                let (it, t, e) = self.data[i];
                [if self.x_axis == 0 { it as f64 } else { t }, e]
            })
            .collect()
    }

    /// Its axes: evaluations or time along x, either of them or both on a
    /// log scale.
    fn axes(&self) -> Axes<'static> {
        let (log_x, log_y) = (self.log_mode == 1 || self.log_mode == 3, self.log_mode >= 2);
        let x_label = if self.x_axis == 0 { crate::i18n::s("plots-loss-evaluations") } else { crate::i18n::s("plots-loss-time") };
        let marker_pad = marker_pad(size::RUN_DOT, 0.0);
        Axes { x_label, y_label: crate::i18n::s("plots-loss-rms-error"), log_x, log_y, x_ticks: None, whole_x: self.x_axis == 0, y_ticks: None, whole_y: false, equal_aspect: false, marker_pad, profile: false, key: &[] }
    }

    /// Its height `width` wide: its y title whole and three major ticks
    /// ([`chart_height`]).
    pub fn height(&self, ui: &Ui, width: f32) -> f32 {
        chart_height(ui, &self.view, &self.axes(), width)
    }

    /// Draws it in `ui`; without a record `hint` in its middle.
    pub fn show(&mut self, ui: &mut Ui, p: &Palette, motion_ms: u64, hint: &str) {
        if self.is_empty() {
            let response = ui.allocate_rect(ui.max_rect(), egui::Sense::hover());
            centred_hint(ui, response.rect, response.rect, hint, p.pencil, size::INSET);
            return;
        }
        let axes = self.axes();
        let (log_x, log_y) = (axes.log_x, axes.log_y);
        let points = self.points();
        let logged = points.iter().filter_map(|q| {
            let x = if log_x { (q[0] > 0.0).then(|| q[0].log10())? } else { q[0] };
            let y = if log_y { (q[1] > 0.0).then(|| q[1].log10())? } else { q[1] };
            Some([x, y])
        });
        let bounds = bounds_of(logged);
        if self.view.follow {
            self.view.fit(bounds);
        } else {
            self.view.home = bounds;
        }
        show_plot(ui, p, "loss_plot", &mut self.view, &axes, motion_ms, |c| {
            c.markers(points.iter().copied(), Marker::Circle, size::RUN_DOT, p.pencil, Stroke::NONE);
        });
    }
}

/// The tooltips of the runs plot's points, each said when it is shown:
/// a library's thousands are not written whenever a run is added.
#[derive(Clone)]
pub struct Labels {
    len: usize,
    said: std::rc::Rc<dyn Fn(usize) -> String>,
}

impl Default for Labels {
    fn default() -> Self {
        Labels { len: 0, said: std::rc::Rc::new(|_| String::new()) }
    }
}

impl std::fmt::Debug for Labels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl Labels {
    /// `len` tooltips, the `i`th as `said` says it.
    pub fn new(len: usize, said: impl Fn(usize) -> String + 'static) -> Self {
        Labels { len, said: std::rc::Rc::new(said) }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn clear(&mut self) {
        *self = Labels::default();
    }

    /// The `i`th tooltip.
    pub fn get(&self, i: usize) -> Option<String> {
        (i < self.len).then(|| (self.said)(i))
    }

    pub fn iter(&self) -> impl Iterator<Item = String> + '_ {
        (0..self.len).map(|i| (self.said)(i))
    }
}

/// The comparison of runs (or of a sweep).
#[derive(Default)]
pub struct ComparisonPlot {
    pub view: View,
    pub x_label: String,
    pub y_label: String,
    pub log_x: bool,
    pub log_y: bool,
    pub ticks: Option<Vec<(f64, String)>>,
    /// The same of the y axis (a column of text plotted up it).
    pub y_ticks: Option<Vec<(f64, String)>>,
    /// `(x, y)` of the trace.
    pub points: Vec<[f64; 2]>,
    /// Lines through some of the points, each in x order: the runs that
    /// differ only in the column along x (a sweep's series), the fits of
    /// one tolerance search, or the runs sorted.
    pub series: Vec<Vec<usize>>,
    /// The points of runs that need the user (a tolerance missed, a fit
    /// that failed), drawn in alert over the others.
    pub exceptions: Vec<usize>,
    /// The points of cancelled runs, each only the step its fit had
    /// reached, and in a sweep's chart of cancelled searches: hollow, and
    /// in no line.
    pub cancelled: std::collections::BTreeSet<usize>,
    /// Marked points (the selected runs or the best of a sweep): a ring.
    pub marked: Vec<[f64; 2]>,
    /// The shown run's point: an ink ring.
    pub shown: Option<[f64; 2]>,
    /// Each point's airfoil, whose profile its tooltip draws: drawn when
    /// first hovered, not for every point as they are set.
    pub airfoils: Vec<Option<std::sync::Arc<spline_airfoil_designer::project::ProjectAirfoil>>>,
    /// The profiles the tooltips drew.
    profiles: crate::profiles::Profiles,
    /// The tolerance the plotted runs share, drawn as a phantom line when
    /// the y axis is their deviation.
    pub tolerance: Option<f64>,
    /// A tooltip for each point (the run it stands for); none for the
    /// refits of a running search.
    pub labels: Labels,
    /// The sweep the chart follows: where its fits fall along x.
    pub plan: Option<SweepPlan>,
    /// Where a Shift-drag started, and the box it draws (as last drawn).
    box_from: Option<Pos2>,
    pub drawn_box: Option<Rect>,
    /// The labelled points in the plot area on screen, as last drawn.
    pub drawn_points: Vec<(usize, Pos2)>,
    /// Where the best fit's label stands, as last drawn.
    pub drawn_best: Option<Rect>,
    /// The axes the points were last set on: their titles and scales.
    set_on: Option<(String, String, bool, bool)>,
}

/// A sweep's plan in the chart, before Fit and while it runs: along the
/// bottom, a ring at each x value it fits (filled once every fit there is
/// made, one that failed too) and a cross at each it leaves out; the best
/// fit so far ringed in ink.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SweepPlan {
    /// The x values fitted, in order, each with whether it is done.
    pub planned: Vec<(f64, bool)>,
    /// The x values of combinations left out (too few control points for
    /// their degree and junctions, or too low a degree for their
    /// continuity) and fitted at no other setting.
    pub left_out: Vec<f64>,
    /// What each value says under the pointer: how many fits are to come
    /// there or made, or why it is left out.
    pub said: Vec<(f64, String)>,
    /// The best fit of the sweep so far.
    pub best: Option<[f64; 2]>,
    /// The log's column of the setting along x, which the chart's
    /// sentence names.
    pub x_column: &'static str,
}

/// The best fit's label in the sweep plan.
fn best_label() -> &'static str {
    crate::i18n::s("plots-best-label")
}

/// What a pointer did in the runs chart.
#[derive(Debug, Clone, PartialEq)]
pub enum ChartPick {
    /// A click on a run's point.
    Clicked(usize),
    /// A box drawn with Shift-drag: the points inside it, and whether they
    /// add to the selection (Ctrl held too).
    Boxed(Vec<usize>, bool),
}

impl ComparisonPlot {
    /// The points with a sweep's plan (or none): the view takes in both.
    /// `hold`: a running job or the background measuring adds the points one
    /// after another, so a view the user zoomed or panned stays where they
    /// put it while the axes stay, and autoscale shows every point again and
    /// follows them.
    pub fn set(&mut self, points: Vec<[f64; 2]>, plan: Option<SweepPlan>, hold: bool) {
        self.points = points;
        self.plan = plan;
        self.series.clear();
        self.exceptions.clear();
        self.cancelled.clear();
        self.shown = None;
        self.airfoils.clear();
        let lx = self.log_x;
        let ly = self.log_y;
        // The tolerance line is in view with the points.
        let line = self.tolerance.zip(self.points.first()).map(|(t, q)| [q[0], t]);
        let logged: Vec<[f64; 2]> =
            self.points.iter().chain(line.as_ref()).map(|q| [if lx { q[0].log10() } else { q[0] }, if ly { q[1].log10() } else { q[1] }]).collect();
        // The plan's x values too, at a height already in view.
        let low = logged.iter().map(|q| q[1]).filter(|y| y.is_finite()).fold(None, |m: Option<f64>, y| Some(m.map_or(y, |m| m.min(y))));
        let plan_xs = self.plan.iter().flat_map(|plan| plan.planned.iter().map(|q| q.0).chain(plan.left_out.iter().copied()));
        let planned: Vec<[f64; 2]> = plan_xs.map(|x| [if lx { x.log10() } else { x }, low.unwrap_or(0.0)]).collect();
        let bounds = bounds_of(logged.into_iter().chain(planned));
        let axes = Some((self.x_label.clone(), self.y_label.clone(), lx, ly));
        if hold && !self.view.follow && axes == self.set_on {
            self.view.hold(bounds);
        } else {
            self.view.fit(bounds);
            self.view.follow = true;
        }
        self.set_on = axes;
    }

    /// Draws the plot; a labelled point clicked, or the labelled points
    /// a Shift-drag boxed.
    pub fn show(&mut self, ui: &mut Ui, p: &Palette, motion_ms: u64) -> Option<ChartPick> {
        // The labelled points are runs to pick, by a click or a box; not in
        // a sweep's chart, where Shift-drag pans, as a drag does.
        let picks = self.plan.is_none() && !self.labels.is_empty();
        self.view.box_select = picks;
        self.view.boxing = self.box_from.is_some();
        // A plan keeps the data clear of its baseline and rings.
        self.view.clear_bottom = if self.plan.is_some() { size::PLAN_BASELINE + size::PLAN_RING } else { 0.0 };
        // A plan with no fit yet has no values up the y axis to show.
        let unmeasured = self.plan.is_some() && self.points.is_empty();
        let whole = |axis: usize| !self.points.is_empty() && self.points.iter().all(|q| q[axis].fract() == 0.0);
        let plan_xs: Vec<f64> = self.plan.iter().flat_map(|plan| plan.planned.iter().map(|q| q.0).chain(plan.left_out.iter().copied())).collect();
        let whole_x = (whole(0) || self.points.is_empty() && !plan_xs.is_empty()) && plan_xs.iter().all(|x| x.fract() == 0.0);
        let axes = Axes {
            x_label: &self.x_label,
            y_label: &self.y_label,
            log_x: self.log_x,
            log_y: self.log_y,
            x_ticks: self.ticks.as_deref(),
            whole_x: self.ticks.is_none() && whole_x,
            y_ticks: if unmeasured { Some(&[]) } else { self.y_ticks.as_deref() },
            whole_y: self.y_ticks.is_none() && whole(1),
            equal_aspect: false,
            // Room for the run marker around every point, so moving the
            // marker never rescales the plot.
            marker_pad: marker_pad(size::SHOWN_RING, 2.0),
            profile: false,
            key: &[],
        };
        let (points, marked, tolerance) = (&self.points, &self.marked, self.tolerance);
        let (series, exceptions, cancelled, shown, plan) = (&self.series, &self.exceptions, &self.cancelled, self.shown, self.plan.as_ref());
        let mut screen: Vec<(usize, Pos2)> = Vec::new();
        let mut best_label = None;
        let mut marks: Vec<(Pos2, &str)> = Vec::new();
        let response = show_plot(ui, p, "comparison_plot", &mut self.view, &axes, motion_ms, |c| {
            screen = points.iter().enumerate().filter_map(|(i, q)| c.screen(*q).filter(|s| c.frame().contains(*s)).map(|s| (i, s))).collect();
            if let Some(plan) = plan {
                paint_plan(c, p, plan);
                marks = plan.said.iter().filter_map(|(x, text)| Some((plan_mark(c, *x)?, text.as_str()))).collect();
            }
            // As in the main plot: the tolerance as a phantom line.
            if let Some(y) = tolerance.zip(points.first()).and_then(|(t, q)| c.screen([q[0], t])).map(|s| s.y) {
                let frame = c.frame();
                if frame.y_range().contains(y) {
                    let line = [egui::pos2(frame.left(), y), egui::pos2(frame.right(), y)];
                    Line::Phantom.draw(&c.painter, &line, Stroke::new(Line::Phantom.width(), p.pencil));
                }
            }
            let line = Stroke::new(Line::Medium.width(), p.pencil);
            for s in series {
                c.polyline(s.iter().map(|&i| points[i]), line, Line::Medium);
            }
            // Ink dots with a sheet halo; past a few hundred, small grey
            // ones, so a cloud of runs reads as its density. Cancelled runs
            // are hollow over them, exceptions in alert over all.
            let finished = points.iter().enumerate().filter(|(i, _)| !cancelled.contains(i)).map(|(_, q)| *q);
            let hollow = || c.markers(cancelled.iter().map(|&i| points[i]), Marker::Circle, size::RUN_MARK, p.sheet, line);
            let alert = exceptions.iter().map(|&i| points[i]);
            if points.len() > size::DENSE_RUNS {
                c.markers(finished, Marker::Circle, size::RUN_MARK_DENSE, p.dense_dot, Stroke::NONE);
                hollow();
                c.markers(alert, Marker::Circle, size::RUN_MARK_DENSE, p.alert, Stroke::NONE);
            } else {
                let halo = Stroke::new(size::RUN_MARK_HALO, p.sheet);
                c.dots(finished, size::RUN_MARK, p.ink, halo);
                hollow();
                c.dots(alert, size::RUN_MARK, p.alert, halo);
            }
            let ring = |color| Stroke::new(Line::Medium.width(), color);
            c.markers(marked.iter().copied(), Marker::Circle, size::MARKED_RING, Color32::TRANSPARENT, ring(p.pencil));
            c.markers(shown, Marker::Circle, size::SHOWN_RING, Color32::TRANSPARENT, ring(p.ink));
            if let Some(best) = plan.and_then(|plan| plan.best) {
                best_label = paint_best(c, p, best);
            }
        });
        self.drawn_best = best_label;
        self.drawn_points = screen.iter().copied().filter(|(i, _)| *i < self.labels.len()).collect();
        // Shift-drag: a box, pencil dashed with a faint ink fill; on release
        // the runs inside it.
        if self.view.box_select && response.drag_started_by(egui::PointerButton::Primary) && ui.input(|i| i.modifiers.shift) {
            self.box_from = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos());
        }
        self.drawn_box = None;
        // A box lasts only while this chart's own drag does: one the chart
        // stopped seeing (the log showed another view, or hid) is dropped,
        // never completed later under a box the user no longer sees.
        if self.box_from.is_some() && !(response.drag_started() || response.dragged() || response.drag_stopped()) {
            self.box_from = None;
        }
        if let Some(from) = self.box_from {
            let frame = response.rect;
            let to = ui.input(|i| i.pointer.interact_pos()).unwrap_or(from);
            let rect = Rect::from_two_pos(from, to).intersect(frame);
            let painter = ui.painter().with_clip_rect(frame);
            painter.rect_filled(rect, 0.0, p.box_fill);
            let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()];
            Line::Dashed.draw(&painter, &corners, Stroke::new(Line::Thin.width(), p.pencil));
            self.drawn_box = Some(rect);
            if response.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                self.box_from = None;
                let inside = self.drawn_points.iter().filter(|(_, q)| rect.contains(*q)).map(|(i, _)| *i).collect();
                return Some(ChartPick::Boxed(inside, ui.input(|i| i.modifiers.command)));
            }
            return None;
        }
        // The run under the pointer: its tooltip, and where runs are picked
        // a click selects it.
        let near = pointed_at(&response).and_then(|at| {
            screen
                .iter()
                .filter(|(i, s)| *i < self.labels.len() && s.distance(at) <= size::HOVER_RUN)
                .min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)))
                .map(|&(i, _)| i)
        });
        let Some(near) = near else {
            // With no run there, the plan's mark under it says what it is.
            let at = response.hover_pos()?;
            let marks = marks.iter().map(|(q, text)| (q.distance(at), text)).filter(|(d, _)| *d <= size::HOVER_RUN);
            let (_, text) = marks.min_by(|a, b| a.0.total_cmp(&b.0))?;
            response.on_hover_text_at_pointer(*text);
            return None;
        };
        if picks {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // Which dot the tooltip is of: a 9-point ink ring on it.
        if let Some(&(_, at)) = screen.iter().find(|(i, _)| *i == near) {
            paint_ring(&ui.painter().with_clip_rect(response.rect), at, size::MARKED_RING, Stroke::new(Line::Medium.width(), p.ink));
        }
        let clicked = picks && response.clicked();
        let outline = self.airfoils.get(near).cloned().flatten().map(|a| self.profiles.of(&a));
        let label = self.labels.get(near).unwrap_or_default();
        response.on_hover_ui_at_pointer(|ui| {
            if let Some(outline) = &outline {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(size::PROFILE[0], size::PROFILE[1]), egui::Sense::hover());
                crate::profiles::paint(ui.painter(), rect, outline, p.pencil);
            }
            ui.label(label);
        });
        clicked.then_some(ChartPick::Clicked(near))
    }
}

/// Where a plot is pointed at. When a finger lifts, the pointer is already
/// gone, but the click still carries the position where it lifted.
pub(crate) fn pointed_at(response: &Response) -> Option<Pos2> {
    response.hover_pos().or_else(|| response.interact_pointer_pos().filter(|_| response.clicked()))
}

/// Where the plan marks the value `x`, on its baseline; none out of view.
fn plan_mark(c: &Canvas, x: f64) -> Option<Pos2> {
    let frame = c.frame();
    c.screen_x(x).filter(|x| frame.x_range().contains(*x)).map(|x| Pos2::new(x, frame.bottom() - size::PLAN_BASELINE))
}

/// The sweep plan along the chart's bottom: a dashed pencil baseline, a
/// ring at each x value fitted (a dot once done), a cross at each left out.
fn paint_plan(c: &Canvas, p: &Palette, plan: &SweepPlan) {
    let frame = c.frame();
    let y = frame.bottom() - size::PLAN_BASELINE;
    let thin = Stroke::new(Line::Thin.width(), p.pencil);
    Line::Dashed.draw(&c.painter, &[Pos2::new(frame.left(), y), Pos2::new(frame.right(), y)], thin);
    for at in plan.left_out.iter().filter_map(|&x| plan_mark(c, x)) {
        // On the sheet, as the rings are: the dashes stop short of it.
        c.painter.rect_filled(Rect::from_center_size(at, EVec2::splat(size::PLAN_CROSS_KNOCKOUT)), 0.0, p.sheet);
        let h = size::PLAN_CROSS / 2.0;
        c.painter.line_segment([at - EVec2::splat(h), at + EVec2::splat(h)], thin);
        c.painter.line_segment([at + EVec2::new(-h, h), at + EVec2::new(h, -h)], thin);
    }
    let r = size::PLAN_RING / 2.0;
    for &(x, done) in &plan.planned {
        let Some(at) = plan_mark(c, x) else { continue };
        // On the sheet, so the dashes do not run through a ring.
        c.painter.circle_filled(at, r, p.sheet);
        if done {
            c.painter.circle_filled(at, r, p.pencil);
        } else {
            paint_ring(&c.painter, at, size::PLAN_RING, thin);
        }
    }
}

/// The best fit of a sweep: an ink ring, and "lowest RMS deviation" in
/// Micro ink on a sheet halo to its right (to its left where it would
/// leave the frame). Where the label stands.
fn paint_best(c: &Canvas, p: &Palette, best: [f64; 2]) -> Option<Rect> {
    let at = c.screen(best).filter(|s| c.frame().contains(*s))?;
    let stroke = Stroke::new(Line::Medium.width(), p.ink);
    paint_ring(&c.painter, at, size::BEST_RING, stroke);
    let galley = c.painter.layout_no_wrap(best_label().to_string(), egui::FontId::proportional(typeface::MICRO), p.ink);
    let off = size::BEST_RING / 2.0 + size::BEST_LABEL_GAP;
    let right = Rect::from_min_size(Pos2::new(at.x + off - size::HALO, at.y - galley.size().y / 2.0), crate::widgets::halo_size(&galley));
    let rect = if right.right() <= c.frame().right() { right } else { right.translate(EVec2::new(-(right.width() + 2.0 * off), 0.0)) };
    Some(crate::widgets::halo_label(&c.painter, p, rect.min, galley))
}

/// The shape chart's key: the thickness and the camber, as their lines.
fn shape_key(p: &Palette) -> [KeyEntry<'static>; 2] {
    [
        KeyEntry { name: crate::i18n::s("plots-shape-thickness"), stroke: Stroke::new(Line::Medium.width(), p.pencil), pattern: Line::Medium },
        KeyEntry { name: crate::i18n::s("plots-shape-camber"), stroke: Stroke::new(Line::Medium.width(), p.edge), pattern: Line::Dashed },
    ]
}

/// The shape chart's axes.
fn shape_axes<'a>(key: &'a [KeyEntry<'a>]) -> Axes<'a> {
    Axes {
        x_label: crate::i18n::s("plots-shape-x"),
        y_label: crate::i18n::s("plots-shape-y"),
        log_x: false,
        log_y: false,
        x_ticks: None,
        whole_x: false,
        y_ticks: None,
        whole_y: false,
        equal_aspect: false,
        marker_pad: marker_pad(size::MAXIMUM_DOT + Line::Thick.width(), Line::Thick.width()),
        profile: false,
        key,
    }
}

/// The shape chart's height `width` wide: its y title whole, three major
/// ticks and its key above the plot area ([`chart_height`]).
pub fn shape_height(ui: &Ui, p: &Palette, view: &View, width: f32) -> f32 {
    chart_height(ui, view, &shape_axes(&shape_key(p)), width)
}

/// Thickness and camber along the chord, in percent, each maximum marked.
pub fn shape_plot(ui: &mut Ui, p: &Palette, shape: &spline_airfoil_designer::bspline_varpro::airfoil::Shape, view: &mut View, motion_ms: u64) {
    let pct = |xs: &[f64], ys: &[f64]| xs.iter().zip(ys).map(|(x, y)| [100.0 * x, 100.0 * y]).collect::<Vec<_>>();
    let thickness = pct(&shape.stations, &shape.thickness);
    let camber = pct(&shape.stations, &shape.camber);
    // Fitted to the chart until zoomed or panned; a double-click or the
    // autoscale button fits it again.
    if view.follow {
        view.fit(bounds_of(thickness.iter().chain(camber.iter()).copied()));
    }
    let key = shape_key(p);
    let axes = shape_axes(&key);
    show_plot(ui, p, "shape_plot", view, &axes, motion_ms, |c| {
        c.polyline(thickness.iter().copied(), Stroke::new(Line::Medium.width(), p.pencil), Line::Medium);
        c.polyline(camber.iter().copied(), Stroke::new(Line::Medium.width(), p.edge), Line::Dashed);
        let halo = Stroke::new(Line::Thick.width(), p.sheet);
        c.dots([[100.0 * shape.max_thickness_x, 100.0 * shape.max_thickness]], size::MAXIMUM_DOT, p.pencil, halo);
        c.dots([[100.0 * shape.max_camber_x, 100.0 * shape.max_camber]], size::MAXIMUM_DOT, p.edge, halo);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A junction's chip says the same of the same junction on a fit and on
    /// a mix, except that the mix was not fitted; Corners on the chip, the
    /// jump that contradicts the continuity above the rest. No line of the
    /// tooltip breaks within a quantity or before its number (review finding
    /// 655).
    #[test]
    fn a_junctions_chip_says_the_same_of_a_fit_and_of_a_mix() {
        let _english = crate::i18n::ThreadLocale::new(crate::i18n::Locale::En);
        let texts = spline_airfoil_designer::analysis::junction_texts(0.0, 0.0, 0.125, 2.0);
        let chip = |mix: bool| JunctionChip::new("at the nose", "C3", false, Some(&texts), mix, None);
        let measures = format!("gap\u{a0}0, angle\u{a0}0°, Δκ\u{a0}{}, Δ\u{a0}dκ/ds\u{a0}{}", texts[2], texts[3]);
        assert_eq!(chip(true), JunctionChip { text: "C3".into(), tip: format!("Junction at the nose, C3: {measures}"), caution: false });
        assert_eq!(chip(false), JunctionChip { tip: format!("Junction at the nose, fitted C3: {measures}"), ..chip(true) });
        let corner = JunctionChip::new("1", "G0", true, None, false, Some("It jumps."));
        assert_eq!(corner, JunctionChip { text: "G0, corner".into(), tip: "It jumps.\nJunction 1, fitted G0".into(), caution: true });
    }

    /// The worst point's triangle in a frame too small for its inset (a
    /// window made tiny) points from the frame's middle on that axis.
    #[test]
    fn the_away_triangle_fits_a_tiny_frame() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter();
            let frame = Rect::from_min_size(Pos2::new(100.0, 100.0), EVec2::new(10.0, 400.0));
            let mark = paint_away(painter, frame, Pos2::new(500.0, 50.0), Color32::BLACK);
            assert!(mark.center().x.is_finite());
            assert!((mark.center().x - frame.center().x).abs() <= size::AWAY_TRIANGLE, "{mark:?}");
        });
        out.textures_delta.clear();
    }

    /// A cleared plot follows its data again but keeps the room its axis
    /// labels took: from there the hysteresis lets the axis shrink to
    /// narrower labels, as pyqtgraph's axis does.
    #[test]
    fn a_reset_view_keeps_its_label_room() {
        let mut view = View { left_text: 20.0, bottom_text: 18.0, follow: false, ..View::default() };
        view.reset();
        assert!(view.follow);
        assert_eq!((view.left_text, view.bottom_text), (20.0, 18.0));
    }

    /// One airfoil after another of about its size keeps the view; one of
    /// another size (millimetres after a unit chord) is fitted, and its
    /// axes say x/c only at unit chord.
    #[test]
    fn another_airfoil_keeps_the_view_unless_it_is_of_another_size() {
        let unit = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41);
        let mut plot = MainPlot::default();
        plot.set_data(&unit);
        assert!(plot.view.follow && plot.unit_chord);
        plot.view.pending = None;
        let thicker = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("0018", true).unwrap().points(41);
        plot.set_data(&thicker);
        assert!(!plot.view.follow && !plot.view.fits_next(), "held");
        let millimetres: Vec<Vec2> = unit.iter().map(|p| p * 250.0).collect();
        plot.set_data(&millimetres);
        assert!(plot.view.follow && plot.view.fits_next(), "fitted");
        assert!(!plot.unit_chord);
    }

    /// A view nobody moved stays for data it holds under the notice's band,
    /// not for data the notice would cover; one the user moved stays for
    /// data it shows a part of.
    #[test]
    fn a_view_nobody_moved_stays_for_what_it_holds_clear_of_the_notice() {
        let shown = Some(PlotBounds::from_min_max([0.0, 0.0], [1.0, 1.0]));
        let data = |top: f64| PlotBounds::from_min_max([0.1, 0.1], [0.9, top]);
        let mut view = View { frame: EVec2::splat(100.0), clear_top: 40.0, home: Some(data(0.5)), ..View::default() };
        let stays = |view: &View| [0.55, 0.7, 1.1].map(|top| view.stays_for(shown, &data(top)));
        assert_eq!(stays(&view), [true, false, false]);
        view.moved = true;
        assert_eq!(stays(&view), [true; 3]);
    }

    /// A zoom to a place asked for while the plot is not drawn (Z with the
    /// trace's tab in front) is gone once the view goes back or is fitted.
    #[test]
    fn a_zoom_not_drawn_yet_does_not_outlive_its_view() {
        let mut plot = MainPlot::default();
        plot.set_data(&[Vec2::new(0.0, 0.0), Vec2::new(0.5, 0.1), Vec2::new(1.0, 0.0)]);
        plot.zoom_on(1, 0.05);
        assert!(plot.view.exact.is_some() && !plot.view.follow);
        plot.put_back(None);
        assert!(plot.view.exact.is_none() && plot.view.follow && plot.view.fits_next(), "back");
        plot.zoom_on(1, 0.05);
        plot.set_data(&[Vec2::new(0.0, 0.0), Vec2::new(125.0, 25.0), Vec2::new(250.0, 0.0)]);
        assert!(plot.view.exact.is_none() && plot.view.follow && plot.view.fits_next(), "fitted to other data");
    }

    /// Autoscale shows the data last fitted again and follows it.
    #[test]
    fn autoscale_shows_the_data_again() {
        let mut view = View::default();
        let data = PlotBounds::from_min_max([0.0, -0.1], [1.0, 0.1]);
        view.fit(Some(data));
        view.pending = None;
        view.follow = false;
        view.autoscale();
        assert!(view.follow);
        assert_eq!(view.pending, Some(data));
    }

    /// At the fixed scale one value of the quantity draws one tooth length
    /// in every run, whatever the run's median, under either law; at the
    /// automatic scale the median is what is fixed (8 points).
    #[test]
    fn a_fixed_comb_draws_one_value_one_length() {
        let run = |reference: f64| CombTeeth { sections: vec![], chord: ChordFrame::UNIT, reference };
        let length = |teeth: &CombTeeth, settings: &CombSettings, value: f64| {
            let (factor, reference) = comb_scale(teeth, settings, 400.0);
            factor * settings.law.length(value, reference)
        };
        for law in [CombLaw::Compressed, CombLaw::Linear] {
            let fixed = CombSettings { law, auto: false, height: 0.05, ..CombSettings::default() };
            for value in [0.3, 1.0, 100.0] {
                let (a, b) = (length(&run(0.5), &fixed, value), length(&run(2.0), &fixed, value));
                assert!((a - b).abs() <= 1e-12 * a.abs(), "{law:?} {value}: {a} against {b}");
            }
            // Small values are true to size under both laws.
            assert!((length(&run(0.5), &fixed, 1e-3) - 0.05e-3).abs() < 1e-9);
            let auto = CombSettings { law, auto: true, ..CombSettings::default() };
            for median in [0.5, 2.0] {
                let drawn = length(&run(median), &auto, median) * 400.0;
                assert!((drawn - f64::from(size::COMB_MEDIAN)).abs() < 1e-9, "{law:?}: the median is {drawn} points");
            }
        }
    }

    /// A power of ten in view whose label has no room leaves the values
    /// between the powers theirs, all of them, so the axis is not without a
    /// number; with room it stands beside its 2 and 5.
    #[test]
    fn a_log_axis_has_a_number_where_no_power_has_room() {
        let labels = |room: Rangef| -> Vec<String> {
            // From a little under 1e-4 to 6e-4, up 100 points.
            let (lo, hi) = (-4.01, 6e-4f64.log10());
            let to_screen = |v: f64| (100.0 * (v - lo) / (hi - lo)) as f32;
            let ticks = axis_ticks((lo, hi), 100.0, true, TickSource::Auto { whole: false }, to_screen, |_| 10.0, room);
            ticks.levels.into_iter().flatten().filter(|(at, _)| fits_along(room, *at, 10.0)).filter_map(|(_, text)| text).collect()
        };
        assert_eq!(labels(Rangef::new(-10.0, 110.0)), ["0.0001", "0.0002", "0.0005"]);
        assert_eq!(labels(Rangef::new(0.0, 100.0)), ["0.0002", "0.0005", "0.0003", "0.0004"]);
    }

    /// A log axis over less than two decades has a line at its power of ten
    /// alone, and numbers at the 2 and the 5 beside it; with two powers of
    /// ten labelled the numbers are those (review finding 280).
    #[test]
    fn a_log_axis_of_one_decade_is_read_by_its_2_and_5() {
        let ticks = |lo: f64, hi: f64| {
            let to_screen = move |v: f64| (200.0 * (v - lo) / (hi - lo)) as f32;
            axis_ticks((lo, hi), 200.0, true, TickSource::Auto { whole: false }, to_screen, |_| 10.0, Rangef::new(0.0, 200.0))
        };
        let labels = |ticks: &AxisTicks| -> Vec<Vec<String>> { ticks.levels.iter().map(|l| l.iter().filter_map(|(_, text)| text.clone()).collect()).collect() };
        // One power of ten in view, from 2.5e-4 to 6.3e-3.
        let one = ticks(-3.6, -2.2);
        assert_eq!(one.levels[0].len(), 1, "one line of the grid");
        assert_eq!(labels(&one), [vec!["0.001"], vec!["0.0005", "0.002", "0.005"], vec![]]);
        // Two of them.
        let two = ticks(-3.6, -1.4);
        assert_eq!(two.levels[0].len(), 2);
        assert_eq!(labels(&two).concat(), ["0.001", "0.01"]);
        // None: every multiple in view, as before.
        assert_eq!(labels(&ticks(-3.8, -3.2)), [["0.0002", "0.0003", "0.0004", "0.0005", "0.0006"]]);
    }

    /// The labels of a linear axis are written one way, with the digits that
    /// tell neighbours apart, wherever the axis is zoomed to (review finding
    /// 295).
    #[test]
    fn the_labels_of_a_zoomed_axis_are_written_one_way() {
        let labels = |lo: f64, hi: f64| -> Vec<String> {
            let ticks = profile_ticks((lo, hi), 400.0, |v| (400.0 * (v - lo) / (hi - lo)) as f32, |text| 6.0 * text.len() as f32);
            ticks.levels.into_iter().flatten().filter_map(|(_, text)| text).collect()
        };
        assert_eq!(labels(-0.00012, 0.00012), ["-0.00010", "-0.00005", "0", "0.00005", "0.00010"]);
        assert_eq!(labels(11999.99, 12000.21), ["12000.00", "12000.05", "12000.10", "12000.15", "12000.20"]);
        assert_eq!(labels(-0.01, 0.42), ["0", "0.1", "0.2", "0.3", "0.4"]);
    }

    /// The zoom readout and the profile's key read in the active
    /// language: in English as before, in German as German engineering
    /// plots say it.
    #[test]
    fn the_readouts_follow_the_language() {
        use crate::i18n::{Locale, ThreadLocale};
        let english = ThreadLocale::new(Locale::En);
        assert_eq!(zoom_words(20.0).as_deref(), Some("Zoomed 20 times"));
        assert_eq!(zoom_words(1.0 / 3.0).as_deref(), Some("Zoomed out 3 times"));
        assert_eq!(zoom_words(1.0), None);
        // A rough orientation: two figures, whole numbers from 10 on, and no
        // "1 times" (review finding 667).
        for (factor, words) in [(4.5833, "Zoomed 4.6 times"), (1.0 / 1.437, "Zoomed out 1.4 times"), (45.833, "Zoomed 46 times"), (1.0 / 12_345.6, "Zoomed out 12346 times"), (1.0008, "Zoomed"), (1.0 / 1.04, "Zoomed")] {
            assert_eq!(zoom_words(factor).as_deref(), Some(words), "{factor}");
        }
        assert_eq!(zoom_words(1.0 + 1e-9), None, "a pan's rounding");
        let args = [("law", "compressed".into()), ("scale", "automatic".into()), ("height", "1".into())];
        assert_eq!(crate::i18n::tf("plots-key-comb", &args), "Comb compressed, automatic scale");
        let args = [("law", "linear".into()), ("scale", "fixed".into()), ("height", "0.05".into())];
        assert_eq!(crate::i18n::tf("plots-key-comb", &args), "Comb linear, fixed scale 0.05");
        drop(english);
        let _german = ThreadLocale::new(Locale::De);
        assert_eq!(zoom_words(20.0).as_deref(), Some("20-fach vergrößert"));
        assert_eq!(zoom_words(1.0 / 3.0).as_deref(), Some("3-fach verkleinert"));
        assert_eq!(zoom_words(1.0008).as_deref(), Some("Gezoomt"));
        let args = [("law", "linear".into()), ("scale", "fixed".into()), ("height", "0.05".into())];
        assert_eq!(crate::i18n::tf("plots-key-comb", &args), "Krümmungskamm linear, fester Maßstab 0.05");
        let args = [("point", "31".into()), ("x", "0.5".into()), ("y", "0.1".into()), ("deviation", "1.20e-05".into()), ("side", "inside".into())];
        assert_eq!(crate::i18n::tf("plots-point-readout-deviation", &args), "Punkt 31: x 0.5, y 0.1. Abweichung 1.20e-05, innerhalb der Kurve");
    }
}
