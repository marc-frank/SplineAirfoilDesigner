//! The sidebar's settings, their limits and the rules that keep them
//! fittable.

use spline_airfoil_designer::bspline_varpro::KnotPlacement;
use spline_airfoil_designer::formatting::number;
use spline_airfoil_designer::models::{
    minimum_control_points, placement_from_value, placement_value, Junction, OptimizationConfig, OptimizerType, Parameterization,
    SplineConfig, ToleranceMetric,
};
use spline_airfoil_designer::project::Run;
use spline_airfoil_designer::Result;

/// Maximum of integer fields without a limit.
pub const UNLIMITED: usize = i32::MAX as usize;

/// The most combinations of a sweep, those it leaves out counted: few
/// enough to list and to draw. The message that refuses more
/// (`fitting-sweep-too-many`) names the number.
pub const MOST_COMBINATIONS: usize = 10_000;

/// An integer field with its range; values are clamped into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntField {
    pub value: usize,
    pub min: usize,
    pub max: usize,
}

impl IntField {
    pub const fn new(value: usize, min: usize, max: usize) -> Self {
        IntField { value, min, max }
    }

    pub fn set(&mut self, value: usize) {
        self.value = value.clamp(self.min, self.max);
    }

    pub fn set_min(&mut self, min: usize) {
        self.min = min;
        self.max = self.max.max(min);
        self.value = self.value.max(min);
    }

    pub fn set_max(&mut self, max: usize) {
        self.max = max;
        self.min = self.min.min(max);
        self.value = self.value.min(max);
    }
}

/// An integer setting that can sweep a range of values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntSweep {
    pub value: IntField,
    pub active: bool,
    pub end: IntField,
    /// Whether the sweep toggle can be turned on.
    pub allowed: bool,
    /// The end the sweep had when it was last turned off (or a sweep
    /// ended): turned on again, it sweeps to it. For the session only.
    pub last_end: Option<usize>,
}

impl IntSweep {
    pub fn new(value: usize, min: usize, max: usize) -> Self {
        IntSweep {
            value: IntField::new(value, min, max),
            active: false,
            end: IntField::new((2 * value).min(max), min, max),
            allowed: true,
            last_end: None,
        }
    }

    /// Turns the sweep on or off. On, it sweeps to the end it had when it
    /// was last turned off (Logbook 7.1, remembered ranges), within the
    /// end's limits; the first time, to twice the value.
    pub fn toggle(&mut self, on: bool) {
        if on == self.active || (on && !self.allowed) {
            return;
        }
        self.active = on;
        if on {
            self.end.min = self.value.min;
            self.end.set(self.last_end.unwrap_or((2 * self.value.value).min(self.value.max)));
        } else {
            self.last_end = Some(self.end.value);
        }
    }

    pub fn set_allowed(&mut self, allowed: bool) {
        if !allowed {
            self.toggle(false);
        }
        self.allowed = allowed;
    }

    /// Both boxes' minimum.
    pub fn set_min(&mut self, min: usize) {
        self.value.set_min(min);
        self.end.set_min(min);
    }

    /// The value box and, while sweeping, the end box.
    fn ends_mut(&mut self) -> Vec<&mut IntField> {
        if self.active {
            vec![&mut self.value, &mut self.end]
        } else {
            vec![&mut self.value]
        }
    }

    fn ends(&self) -> Vec<usize> {
        if self.active {
            vec![self.value.value, self.end.value]
        } else {
            vec![self.value.value]
        }
    }

    /// The smallest and the largest of the swept values.
    pub fn range(&self) -> (usize, usize) {
        let (a, b) = (self.value.value, if self.active { self.end.value } else { self.value.value });
        (a.min(b), a.max(b))
    }

    /// How many values it sweeps.
    fn count(&self) -> usize {
        let (low, high) = self.range();
        high - low + 1
    }

    /// The swept values, ascending.
    pub fn values(&self) -> Vec<usize> {
        let (low, high) = self.range();
        (low..=high).collect()
    }
}

/// A floating-point setting that can sweep a range with a step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloatSweep {
    pub value: f64,
    pub active: bool,
    pub end: f64,
    pub step: f64,
    pub single_step: f64,
    /// The end and the step the sweep had when it was last turned off (or
    /// a sweep ended): turned on again, it takes them. For the session only.
    pub last_range: Option<(f64, f64)>,
}

impl FloatSweep {
    pub fn new(value: f64, single_step: f64) -> Self {
        FloatSweep { value, active: false, end: value, step: single_step, single_step, last_range: None }
    }

    /// Turns the sweep on or off. On, it takes the end and the step it had
    /// when it was last turned off (Logbook 7.1, remembered ranges); the
    /// first time, from the value (or one step) to ten times it by the value.
    pub fn toggle(&mut self, on: bool) {
        if on == self.active {
            return;
        }
        self.active = on;
        if on {
            let start = if self.value != 0.0 { self.value } else { self.single_step };
            (self.end, self.step) = self.last_range.unwrap_or((10.0 * start, start));
        } else {
            self.last_range = Some((self.end, self.step));
        }
    }

    /// How many values it sweeps, at most 1000.
    fn count(&self) -> usize {
        if !self.active {
            return 1;
        }
        // Limited before it is a whole number: that of a wide range can be
        // more than a `usize` holds, which has 32 bits in the browser.
        ((self.value - self.end).abs() / self.step * (1.0 + 1e-9)).floor().min(999.0) as usize + 1
    }

    /// The swept values: from the smaller end by the step.
    pub fn values(&self) -> Vec<f64> {
        if !self.active {
            return vec![self.value];
        }
        let low = self.value.min(self.end);
        (0..self.count()).map(|i| round12(low + i as f64 * self.step)).collect()
    }
}

/// `float(f"{v:.12g}")`.
fn round12(v: f64) -> f64 {
    spline_airfoil_designer::formatting::format_spec(v, ".12g").parse().unwrap_or(v)
}

/// What a change touched, for the curve rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Degree,
    Count,
    Sections,
    Continuity,
    Other,
}

/// The settings that have no limits and no sweep: kept by [`Settings`],
/// whose fields they read as, and copied whole into [`Values`].
#[derive(Debug, Clone, PartialEq)]
pub struct Choices {
    pub optimizer: OptimizerType,
    /// Tolerance goal (else a fixed count).
    pub tolerance_goal: bool,
    pub auto_tolerance: bool,
    pub tolerance: f64,
    /// What the tolerance limits.
    pub tolerance_metric: ToleranceMetric,
    pub knot_placement: KnotPlacement,
    pub parameterization: Parameterization,
    /// Every section is one Bezier curve: the control points are one more
    /// than the degree, and either sets the other.
    pub bezier: bool,
    /// The order and the kind chosen; Direct LSQ reads the order alone
    /// ([`Self::continuity_spec`]).
    pub continuity: Junction,
    /// Join with G0 a junction that sits on a corner of the data.
    pub corners: bool,
    /// Each junction's own continuity, or None where it follows Continuity.
    pub per_junction: Vec<Option<Junction>>,
    /// Smallest spacing of free knots, as a fraction of a section.
    pub knot_gap: f64,
    pub optimize_junctions: bool,
}

/// Every setting of the sidebar.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    choices: Choices,
    pub sections: IntSweep,
    pub degree: IntSweep,
    pub control_points: IntSweep,
    pub smoothing: FloatSweep,
}

impl std::ops::Deref for Settings {
    type Target = Choices;

    fn deref(&self) -> &Choices {
        &self.choices
    }
}

impl std::ops::DerefMut for Settings {
    fn deref_mut(&mut self) -> &mut Choices {
        &mut self.choices
    }
}

impl Default for Settings {
    /// The defaults of the models (one set of defaults).
    fn default() -> Self {
        let (c, o) = (SplineConfig::default(), OptimizationConfig::default());
        let choices = Choices {
            optimizer: o.optimizer,
            tolerance_goal: o.tolerance.is_some(),
            auto_tolerance: true,
            tolerance: o.tolerance.unwrap_or(1e-5),
            tolerance_metric: o.tolerance_metric,
            knot_placement: o.knot_placement,
            parameterization: o.parameterization,
            bezier: c.bezier,
            continuity: c.continuity,
            corners: c.split_at_corners,
            per_junction: c.junction_continuity.into_iter().map(Some).collect(),
            knot_gap: o.min_knot_gap,
            optimize_junctions: o.optimize_le_position,
        };
        let mut s = Settings {
            choices,
            sections: IntSweep::new(c.num_sections, 1, UNLIMITED),
            degree: IntSweep::new(c.degree, 1, UNLIMITED),
            control_points: IntSweep::new(c.num_control_points, 2, UNLIMITED),
            smoothing: FloatSweep::new(o.smoothing_weight, o.smoothing_weight),
        };
        s.optimizer_changed();
        s
    }
}

/// The values of the settings, without their limits: what undo restores.
#[derive(Debug, Clone, PartialEq)]
pub struct Values {
    choices: Choices,
    sections: usize,
    degree: usize,
    control_points: usize,
    smoothing: f64,
    degree_sweep: (bool, usize),
    count_sweep: (bool, usize),
    sections_sweep: (bool, usize),
    smoothing_sweep: (bool, f64, f64),
}

impl Values {
    /// The values as kept between sessions (without the sweeps, which
    /// start off).
    pub fn to_json(&self) -> serde_json::Value {
        // Every field by name: without a new one here this does not compile.
        let Values { choices, sections, degree, control_points, smoothing, degree_sweep: _, count_sweep: _, sections_sweep: _, smoothing_sweep: _ } = self;
        let Choices {
            optimizer,
            tolerance_goal,
            auto_tolerance,
            tolerance,
            tolerance_metric,
            knot_placement,
            parameterization,
            bezier,
            continuity,
            corners,
            per_junction,
            knot_gap,
            optimize_junctions,
        } = choices;
        serde_json::json!({
            "optimizer": optimizer.value(),
            "tolerance_goal": tolerance_goal,
            "auto_tolerance": auto_tolerance,
            "tolerance": tolerance,
            "tolerance_metric": tolerance_metric.value(),
            "knot_placement": placement_value(*knot_placement),
            "parameterization": parameterization.value(),
            "sections": sections,
            "degree": degree,
            "bezier": bezier,
            "continuity": continuity.order,
            "geometric": continuity.geometric,
            "corners": corners,
            "control_points": control_points,
            "per_junction": per_junction.iter().map(|own| own.map(|j| j.to_string())).collect::<Vec<_>>(),
            "knot_gap": knot_gap,
            // Not "smoothing", the key of the weight scaled by the knots
            // (1e-3 of that is about 5e-12 of this): an old value is not read.
            "bending_weight": smoothing,
            "optimize_junctions": optimize_junctions,
        })
    }

    /// Values read back from [`Values::to_json`]: a missing or unreadable
    /// entry keeps its value in `defaults`, and every sweep is off.
    pub fn from_json(json: &serde_json::Value, defaults: &Values) -> Values {
        let d = &defaults.choices;
        let get = |key: &str| json.get(key);
        let flag = |key: &str, default: bool| get(key).and_then(serde_json::Value::as_bool).unwrap_or(default);
        let count = |key: &str, default: usize| get(key).and_then(serde_json::Value::as_u64).map_or(default, |v| v.min(UNLIMITED as u64) as usize);
        let float = |key: &str, default: f64, ok: fn(f64) -> bool| get(key).and_then(serde_json::Value::as_f64).filter(|v| ok(*v)).unwrap_or(default);
        let text = |key: &str| get(key).and_then(serde_json::Value::as_str);
        let continuity = Junction { order: count("continuity", d.continuity.order).min(3), geometric: flag("geometric", d.continuity.geometric) };
        let per_junction = match get("per_junction") {
            Some(serde_json::Value::Array(own)) => own.iter().map(|e| e.as_str()?.parse().ok()).collect(),
            // Of a version before: a text with an entry for every junction.
            Some(serde_json::Value::String(text)) => {
                text.replace([',', ';'], " ").split_whitespace().map(|e| set_apart(e.parse().ok()?, continuity)).collect()
            }
            _ => d.per_junction.clone(),
        };
        let choices = Choices {
            optimizer: text("optimizer").map_or(d.optimizer, |t| OptimizerType::from_value(t).0),
            tolerance_goal: flag("tolerance_goal", d.tolerance_goal),
            auto_tolerance: flag("auto_tolerance", d.auto_tolerance),
            tolerance: float("tolerance", d.tolerance, |v| v.is_finite() && v > 0.0),
            tolerance_metric: text("tolerance_metric").and_then(|t| ToleranceMetric::from_value(t).ok()).unwrap_or(d.tolerance_metric),
            knot_placement: text("knot_placement").and_then(|t| placement_from_value(t).ok()).unwrap_or(d.knot_placement),
            parameterization: text("parameterization").and_then(|t| Parameterization::from_value(t).ok()).unwrap_or(d.parameterization),
            bezier: flag("bezier", d.bezier),
            continuity,
            corners: flag("corners", d.corners),
            per_junction,
            knot_gap: float("knot_gap", d.knot_gap, |v| v.is_finite() && v >= 0.0),
            optimize_junctions: flag("optimize_junctions", d.optimize_junctions),
        };
        Values {
            choices,
            sections: count("sections", defaults.sections),
            degree: count("degree", defaults.degree),
            control_points: count("control_points", defaults.control_points),
            smoothing: float("bending_weight", defaults.smoothing, |v| v.is_finite() && v >= 0.0),
            degree_sweep: (false, defaults.degree_sweep.1),
            count_sweep: (false, defaults.count_sweep.1),
            sections_sweep: (false, defaults.sections_sweep.1),
            smoothing_sweep: (false, defaults.smoothing_sweep.1, defaults.smoothing_sweep.2),
        }
    }
}

/// Which controls show and which are enabled (19.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View {
    pub varpro: bool,
    pub tolerance_mode: bool,
    pub has_junctions: bool,
    pub editable: bool,
    pub tolerance_enabled: bool,
    pub auto_enabled: bool,
    pub junction_controls_enabled: bool,
    pub smoothing_enabled: bool,
    /// The Knot spacing label: VarPro with free knots.
    pub free_knots: bool,
    /// The Knot spacing field: also editable.
    pub knot_gap_enabled: bool,
}

impl Settings {
    pub fn varpro(&self) -> bool {
        self.optimizer == OptimizerType::VarPro
    }

    pub fn tolerance_mode(&self) -> bool {
        self.varpro() && self.tolerance_goal
    }

    /// Whether the next fit, or a step of its sweep, has junctions.
    pub fn has_junctions(&self) -> bool {
        self.sections.ends().into_iter().any(|sections| sections > 1)
    }

    pub fn view(&self, fitting: bool) -> View {
        let editable = !fitting;
        let tolerance_mode = self.tolerance_mode();
        let has_junctions = self.has_junctions();
        let free_knots = self.varpro() && self.knot_placement == KnotPlacement::Free;
        View {
            varpro: self.varpro(),
            tolerance_mode,
            has_junctions,
            editable,
            tolerance_enabled: editable && tolerance_mode && !self.auto_tolerance,
            auto_enabled: editable && tolerance_mode,
            junction_controls_enabled: editable && has_junctions,
            smoothing_enabled: true,
            free_knots,
            knot_gap_enabled: editable && free_knots,
        }
    }

    /// Runs after the optimizer, goal, Auto, Bezier or section count
    /// change, after undo and redo, and after applying a run: a sweep of the
    /// count stops in tolerance mode (with Bezier the degree's too: the
    /// search goes through the degrees itself), a sweep of the smoothing
    /// weight under an optimizer that does not read it (Direct LSQ, which
    /// hides the setting; the range is kept for the sweep's next turn on),
    /// then the curve rule runs.
    pub fn optimizer_changed(&mut self) {
        let tolerance_mode = self.tolerance_mode();
        if tolerance_mode && self.control_points.active {
            self.control_points.toggle(false);
            self.keep_curve_valid(Change::Count);
        }
        if !self.optimizer.reads_smoothing() {
            self.smoothing.toggle(false);
        }
        self.control_points.set_allowed(!tolerance_mode);
        self.degree.set_allowed(!(tolerance_mode && self.bezier));
        self.keep_curve_valid(Change::Other);
    }

    /// Bezier: the control points are one more than the degree, and a sweep
    /// of the one is a sweep of the other. The count follows the degree, or
    /// with `count_leads` the degree the count.
    fn pair_bezier(&mut self, count_leads: bool) {
        fn follow(leader: IntSweep, follower: &mut IntSweep, offset: isize) {
            let moved = |v: usize| (v as isize + offset).max(0) as usize;
            follower.value.set(moved(leader.value.value));
            follower.toggle(leader.active);
            if follower.active {
                follower.end.set(moved(leader.end.value));
            }
        }
        if count_leads {
            follow(self.control_points, &mut self.degree, -1);
        }
        // What the degree's limits made of it is the count's too.
        follow(self.degree, &mut self.control_points, 1);
    }

    /// Bezier: the degree (and with it the count) that the junctions allow.
    /// A degree or count just set gives way in the continuity, as without
    /// Bezier; otherwise the degree goes up to the lowest that has room for
    /// the junctions' conditions.
    fn keep_bezier_valid(&mut self, changed: Change) {
        self.pair_bezier(changed == Change::Count);
        let sections = *self.sections.ends().iter().max().unwrap();
        let own = self.junction_orders(sections).1;
        let fits = |s: &Settings, degree: usize| {
            let orders = s.junction_orders(sections).0;
            degree >= orders.iter().copied().max().unwrap_or(0) && degree + 1 >= minimum_control_points(&orders, degree)
        };
        let lowest = *self.degree.ends().iter().min().unwrap();
        if matches!(changed, Change::Degree | Change::Count) && !own {
            while !fits(self, lowest) && self.continuity.order > 0 {
                self.continuity.order -= 1;
            }
        }
        if !fits(self, lowest) {
            let enough = (lowest..=lowest + 64).find(|&d| fits(self, d)).unwrap_or(lowest);
            for end in self.degree.ends_mut() {
                if end.value < enough {
                    end.set(enough);
                }
            }
        }
        self.pair_bezier(false);
    }

    /// Continuity as the junctions are fitted with it: as chosen, or
    /// parametric under Direct LSQ.
    pub fn continuity_spec(&self) -> Junction {
        Junction { geometric: self.varpro() && self.continuity.geometric, ..self.continuity }
    }

    /// The junctions of the sections set.
    fn junctions(&self) -> usize {
        self.sections.value.value.saturating_sub(1)
    }

    /// Junction `i`'s own continuity: None where it follows Continuity, as
    /// every junction does under Direct LSQ.
    fn own_continuity(&self, i: usize) -> Option<Junction> {
        self.per_junction.get(i).copied().flatten().filter(|_| self.varpro())
    }

    /// The continuity the next fit gives each junction (the junction
    /// chain): its own, or Continuity.
    pub fn junction_specs(&self) -> Vec<Junction> {
        let continuity = self.continuity_spec();
        (0..self.junctions()).map(|i| self.own_continuity(i).unwrap_or(continuity)).collect()
    }

    /// Which junctions have a continuity of their own, whether or not it
    /// equals Continuity.
    pub fn junction_overrides(&self) -> Vec<bool> {
        (0..self.junctions()).map(|i| self.own_continuity(i).is_some()).collect()
    }

    /// Sets junction `i` to `spec`, or with None back to Continuity.
    pub fn set_junction(&mut self, i: usize, spec: Option<Junction>) {
        if let Some(own) = self.per_junction.get_mut(i) {
            *own = spec;
        }
    }

    /// The orders of the junctions of `sections` sections, and whether one
    /// among them has a continuity of its own: only for the section count
    /// set, as a sweep's step of another count joins every junction with
    /// Continuity. Of junctions all alike two at most are given: they ask
    /// for as much as any more, and the end of a sweep can be any number.
    pub fn junction_orders(&self, sections: usize) -> (Vec<usize>, bool) {
        if sections == self.sections.value.value && self.junction_overrides().contains(&true) {
            (self.junction_specs().iter().map(|j| j.order).collect(), true)
        } else {
            (vec![self.continuity.order; sections.saturating_sub(1).min(2)], false)
        }
    }

    /// Keeps degree, control points, sections and continuity fittable (19.7).
    pub fn keep_curve_valid(&mut self, changed: Change) {
        // An entry for each junction: a new one follows Continuity.
        let junctions = self.junctions();
        self.per_junction.resize(junctions, None);
        if self.bezier {
            self.keep_bezier_valid(changed);
        }
        self.keep_counts_valid(if self.bezier { Change::Other } else { changed });
        if self.bezier {
            // A minimum the rules raised: the pair again, from the count.
            let raised = self.control_points.value.value > self.degree.value.value + 1;
            self.pair_bezier(raised);
        }
    }

    fn keep_counts_valid(&mut self, changed: Change) {
        let open_sweep = self.control_points.active && (self.degree.active || self.sections.active);
        let low = |w: &IntSweep| -> Vec<usize> { pick_end(w, open_sweep, |a, b| a < b) };
        let high = |w: &IntSweep| -> Vec<usize> { pick_end(w, open_sweep, |a, b| a > b) };
        let orders = |s: &Settings| s.junction_orders(low(&s.sections).iter().map(|&i| s.sections.ends()[i]).max().unwrap()).0;
        let need = |s: &Settings| {
            let degree = low(&s.degree).iter().map(|&i| s.degree.ends()[i]).max().unwrap();
            minimum_control_points(&orders(s), degree)
        };
        let own = self.junction_orders(low(&self.sections).iter().map(|&i| self.sections.ends()[i]).max().unwrap()).1;

        // 1. Degree against the continuity.
        let lowest = *self.degree.ends().iter().min().unwrap();
        let top = orders(self).into_iter().max().unwrap_or(0);
        if top > lowest {
            if matches!(changed, Change::Degree | Change::Count) && !own {
                self.continuity.order = self.continuity.order.min(lowest);
            } else {
                for end in self.degree.ends_mut() {
                    if end.value < top {
                        end.set(top);
                    }
                }
            }
        }
        // 2. Control points against degree and continuity.
        let have = high(&self.control_points).iter().map(|&i| self.control_points.ends()[i]).min().unwrap();
        if need(self) > have {
            if changed == Change::Count {
                let lowered = low(&self.degree);
                let mut ends = self.degree.ends_mut();
                for i in lowered {
                    if ends[i].value > have.saturating_sub(1) {
                        ends[i].set(have.saturating_sub(1));
                    }
                }
                if need(self) > have && self.sections.active {
                    let floor = self.sections.value.value.max(2);
                    if self.sections.end.value > floor {
                        self.sections.end.set(floor);
                    }
                }
                while need(self) > have && !own && self.continuity.order > 0 {
                    self.continuity.order -= 1;
                }
            } else {
                let need = need(self);
                let raised = high(&self.control_points);
                let mut ends = self.control_points.ends_mut();
                for i in raised {
                    if ends[i].value < need {
                        ends[i].set(need);
                    }
                }
            }
        }
        // 3. Hard minimums.
        let (fixed_orders, fixed) = self.junction_orders(self.sections.value.value);
        let degree_min = if fixed { fixed_orders.iter().copied().max().unwrap_or(0).max(1) } else { 1 };
        self.degree.set_min(degree_min);
        let count_min = if fixed { minimum_control_points(&fixed_orders, degree_min) } else { 2 };
        self.control_points.set_min(count_min);
        // 4. Sweep caps.
        let mut degree_cap = self.degree.value.max;
        let mut sections_cap = self.sections.value.max;
        // (Bezier: the count goes with the degree, and caps neither.)
        if !self.control_points.active && !self.bezier {
            let have = self.control_points.value.value;
            degree_cap = have.saturating_sub(1).max(degree_min);
            let order = self.continuity.order;
            let fitting = (1..=sections_cap.min(3)).rev().find(|&k| minimum_control_points(&vec![order; k - 1], 1) <= have).unwrap_or(1);
            if fitting < 3 {
                sections_cap = fitting;
            }
            sections_cap = sections_cap.max(self.sections.value.value);
        }
        self.degree.end.set_max(degree_cap);
        self.sections.end.set_max(sections_cap);
    }

    /// `settle`, and what its rules changed beyond the user's change, a
    /// note for each field (Logbook 7.1): its row's key and "Raised to 5
    /// for G3", in the words of the change that caused it.
    pub fn settle_noting(&mut self, before: &Settings) -> Vec<(&'static str, String)> {
        let asked = self.clone();
        self.settle(before);
        adjustments(before, &asked, self)
    }

    /// Settings after a user change from `before`: the rules for what changed.
    pub fn settle(&mut self, before: &Settings) {
        let sweep_changed =
            |a: &IntSweep, b: &IntSweep| a.value.value != b.value.value || a.active != b.active || a.end.value != b.end.value;
        if sweep_changed(&self.degree, &before.degree) {
            self.keep_curve_valid(Change::Degree);
        }
        if sweep_changed(&self.control_points, &before.control_points) {
            self.keep_curve_valid(Change::Count);
        }
        if sweep_changed(&self.sections, &before.sections) {
            self.keep_curve_valid(Change::Sections);
        }
        if self.continuity.order != before.continuity.order {
            self.keep_curve_valid(Change::Continuity);
        }
        if self.per_junction != before.per_junction {
            self.keep_curve_valid(Change::Other);
        }
        if self.optimizer != before.optimizer
            || self.bezier != before.bezier
            || self.tolerance_goal != before.tolerance_goal
            || self.auto_tolerance != before.auto_tolerance
            || self.sections.value.value != before.sections.value.value
        {
            self.optimizer_changed();
        }
    }

    /// The spline settings of the sidebar.
    pub fn spline_config(&self) -> Result<SplineConfig> {
        // An entry for every junction, or none where all are Continuity's.
        let mut junctions = self.junction_specs();
        if junctions.iter().all(|spec| *spec == self.continuity_spec()) {
            junctions.clear();
        }
        SplineConfig {
            degree: self.degree.value.value,
            num_control_points: self.control_points.value.value,
            num_sections: self.sections.value.value,
            continuity: self.continuity_spec(),
            junction_continuity: junctions,
            bezier: self.bezier,
            split_at_corners: self.corners,
        }
        .validated()
    }

    /// The fit settings of the sidebar (the tolerance as set; the caller
    /// updates an automatic tolerance first).
    pub fn optimization_config(&self) -> Result<OptimizationConfig> {
        OptimizationConfig {
            optimizer: self.optimizer,
            optimize_le_position: self.optimize_junctions && self.has_junctions(),
            smoothing_weight: self.smoothing.value,
            parameterization: self.parameterization,
            tolerance: self.tolerance_mode().then_some(self.tolerance),
            tolerance_metric: self.tolerance_metric,
            knot_placement: self.knot_placement,
            min_knot_gap: self.knot_gap,
        }
        .validated()
    }

    /// Sets the sidebar to a run's settings as they were set (19.10), not
    /// as fitted: a junction a corner joined with G0 keeps the continuity
    /// chosen for it. The next fit cuts the airfoil for the section count.
    pub fn apply_run(&mut self, run: &Run) {
        self.apply_configs(&run.spline_config, &run.optimization_config);
    }

    /// Sets the sidebar to the settings `c` and `o` (a run's or a search's),
    /// every sweep off: they are one fit's, and the next fit is that fit
    /// again. A sweep turned off keeps its range for its next turn on.
    pub fn apply_configs(&mut self, c: &SplineConfig, o: &OptimizationConfig) {
        self.stop_sweeps();
        self.release_limits();
        self.optimizer = o.optimizer;
        self.tolerance_goal = o.tolerance.is_some();
        if let Some(t) = o.tolerance {
            self.auto_tolerance = false;
            self.tolerance = t.max(1e-9);
            self.tolerance_metric = o.tolerance_metric;
        }
        self.knot_placement = o.knot_placement;
        self.parameterization = o.parameterization;
        self.sections.value.set(c.num_sections);
        self.continuity = c.continuity;
        self.bezier = c.bezier;
        self.degree.value.set(c.degree);
        self.corners = c.split_at_corners;
        self.control_points.value.set(c.num_control_points);
        self.per_junction = c.junction_continuity.iter().map(|&j| set_apart(j, self.continuity_spec())).collect();
        self.knot_gap = o.min_knot_gap;
        self.smoothing.value = o.smoothing_weight.max(0.0);
        self.optimize_junctions = o.optimize_le_position;
        self.optimizer_changed();
    }

    pub fn values(&self) -> Values {
        Values {
            choices: self.choices.clone(),
            sections: self.sections.value.value,
            degree: self.degree.value.value,
            control_points: self.control_points.value.value,
            smoothing: self.smoothing.value,
            degree_sweep: (self.degree.active, self.degree.end.value),
            count_sweep: (self.control_points.active, self.control_points.end.value),
            sections_sweep: (self.sections.active, self.sections.end.value),
            smoothing_sweep: (self.smoothing.active, self.smoothing.end, self.smoothing.step),
        }
    }

    /// Takes back the limits the rules set for the values there are
    /// ([`Self::keep_curve_valid`], steps 3 and 4), before other values
    /// come: the rules then set them anew for those.
    fn release_limits(&mut self) {
        self.degree.value.min = 1;
        self.control_points.value.min = 2;
        for sweep in [&mut self.degree, &mut self.control_points, &mut self.sections] {
            (sweep.end.min, sweep.end.max) = (sweep.value.min, sweep.value.max);
        }
    }

    /// Sets every value, then runs the rules, which may adjust them.
    pub fn restore(&mut self, v: &Values) {
        self.release_limits();
        self.choices = v.choices.clone();
        self.sections.value.set(v.sections);
        self.degree.value.set(v.degree);
        self.control_points.value.set(v.control_points);
        self.smoothing.value = v.smoothing;
        let int = |w: &mut IntSweep, (active, end): (bool, usize)| {
            if active && !w.allowed {
                w.allowed = true;
            }
            w.toggle(active);
            if active {
                w.end.set(end);
            }
        };
        int(&mut self.degree, v.degree_sweep);
        int(&mut self.control_points, v.count_sweep);
        int(&mut self.sections, v.sections_sweep);
        let (active, end, step) = v.smoothing_sweep;
        self.smoothing.toggle(active);
        if active {
            self.smoothing.end = end;
            self.smoothing.step = step;
        }
        self.optimizer_changed();
    }

    /// Sets every setting to its default, the value the window starts with
    /// on a first run ([`Settings::default`], the models' defaults, spec
    /// 5.4 and 19.4): Auto checked and every sweep off (each keeps its last
    /// range for the session). The limits the airfoil sets stay; the caller
    /// runs the rules and derives the tolerance under Auto.
    pub fn restore_defaults(&mut self) {
        self.restore(&Settings::default().values());
    }

    /// Whether the fields hold the default settings: restoring them, with
    /// the rules after, would change nothing. Under Auto the tolerance is
    /// the airfoil's, not a setting.
    pub fn holds_defaults(&self) -> bool {
        let mut defaults = self.clone();
        defaults.restore_defaults();
        defaults.settle(self);
        if defaults.auto_tolerance && self.auto_tolerance {
            defaults.tolerance = self.tolerance;
        }
        defaults.values() == self.values()
    }

    /// Turns every sweep off.
    pub fn stop_sweeps(&mut self) {
        self.sections.toggle(false);
        self.degree.toggle(false);
        self.control_points.toggle(false);
        self.smoothing.toggle(false);
    }

    /// Why a sweep of these settings cannot be fitted: it has more than
    /// [`MOST_COMBINATIONS`]. None is listed of one that has, so ask before
    /// [`sweep_axes`].
    pub fn sweep_too_many(&self) -> Option<&'static str> {
        let combinations = swept(self).into_iter().map(|axis| match axis {
            Axis::Degree => self.degree.count(),
            Axis::ControlPoints => self.control_points.count(),
            Axis::Sections => self.sections.count(),
            Axis::Smoothing => self.smoothing.count(),
        });
        (combinations.fold(1, usize::saturating_mul) > MOST_COMBINATIONS).then(|| crate::i18n::s("fitting-sweep-too-many"))
    }

    /// Whether any setting sweeps.
    pub fn sweeping(&self) -> bool {
        self.degree.active || self.control_points.active || self.sections.active || self.smoothing.active
    }
}

/// Indices into `ends()`: all of them, or with `open` only the one that
/// `better` picks (the first on ties).
fn pick_end(w: &IntSweep, open: bool, better: impl Fn(usize, usize) -> bool) -> Vec<usize> {
    let ends = w.ends();
    if !open {
        return (0..ends.len()).collect();
    }
    vec![(0..ends.len()).fold(0, |b, i| if better(ends[i], ends[b]) { i } else { b })]
}

/// A junction's own continuity out of a run's `entry` for it: an entry that
/// is Continuity's (`continuity`) follows it, as a run does not say which
/// junctions were set apart.
fn set_apart(entry: Junction, continuity: Junction) -> Option<Junction> {
    (entry != continuity).then_some(entry)
}

/// A swept setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Degree,
    ControlPoints,
    Sections,
    Smoothing,
}

impl Axis {
    /// Its name in the active language, as the runs chart's axis title.
    pub fn name(self) -> &'static str {
        crate::i18n::s(match self {
            Axis::Degree => "fitting-axis-degree",
            Axis::ControlPoints => "fitting-axis-control-points",
            Axis::Sections => "fitting-axis-sections",
            Axis::Smoothing => "fitting-axis-smoothing",
        })
    }

    /// Its name inside a sentence ("over degree and control points").
    pub fn in_sentence(self) -> &'static str {
        crate::i18n::s(match self {
            Axis::Degree => "fitting-over-degree",
            Axis::ControlPoints => "fitting-over-control-points",
            Axis::Sections => "fitting-over-sections",
            Axis::Smoothing => "fitting-over-smoothing",
        })
    }

    /// The log's column of the setting (the column's own name, a key).
    pub fn column(self) -> &'static str {
        match self {
            Axis::Degree => "Degree",
            Axis::ControlPoints => "Control points",
            Axis::Sections => "Sections",
            Axis::Smoothing => "Smoothing",
        }
    }
}

/// A value of a swept setting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AxisValue {
    Int(usize),
    Float(f64),
}

impl AxisValue {
    pub fn as_f64(self) -> f64 {
        match self {
            AxisValue::Int(i) => i as f64,
            AxisValue::Float(f) => f,
        }
    }

    pub fn label(self) -> String {
        match self {
            AxisValue::Int(i) => i.to_string(),
            AxisValue::Float(f) => number(f, ".5g"),
        }
    }
}

/// The swept axes, in sidebar order.
fn swept(s: &Settings) -> Vec<Axis> {
    let axes = [
        (Axis::Degree, s.degree.active),
        // Bezier: the count goes with the degree, one axis for both.
        (Axis::ControlPoints, s.control_points.active && !s.bezier),
        (Axis::Sections, s.sections.active),
        (Axis::Smoothing, s.smoothing.active),
    ];
    axes.into_iter().filter(|(_, active)| *active).map(|(axis, _)| axis).collect()
}

/// The swept axes with their values, in sidebar order.
pub fn sweep_axes(s: &Settings) -> Vec<(Axis, Vec<AxisValue>)> {
    let ints = |w: &IntSweep| w.values().into_iter().map(AxisValue::Int).collect();
    let values = |axis: Axis| match axis {
        Axis::Degree => ints(&s.degree),
        Axis::ControlPoints => ints(&s.control_points),
        Axis::Sections => ints(&s.sections),
        Axis::Smoothing => s.smoothing.values().into_iter().map(AxisValue::Float).collect(),
    };
    swept(s).into_iter().map(|axis| (axis, values(axis))).collect()
}

/// The settings of one sweep combination.
pub fn combination_configs(
    base: &SplineConfig,
    opt: &OptimizationConfig,
    values: &[(Axis, AxisValue)],
) -> (SplineConfig, OptimizationConfig) {
    let mut c = base.clone();
    let mut o = opt.clone();
    for &(axis, value) in values {
        match (axis, value) {
            (Axis::Degree, AxisValue::Int(v)) => c.degree = v,
            (Axis::ControlPoints, AxisValue::Int(v)) => c.num_control_points = v,
            (Axis::Sections, AxisValue::Int(v)) => {
                c.num_sections = v;
                if c.junction_continuity.len() + 1 != v {
                    c.junction_continuity.clear();
                }
            }
            (Axis::Smoothing, AxisValue::Float(v)) => o.smoothing_weight = v,
            _ => unreachable!("axis and value kinds match"),
        }
    }
    if c.bezier {
        c.num_control_points = c.degree + 1;
    }
    (c, o)
}

/// A sweep's combination: a value of each swept setting.
pub type Combination = Vec<(Axis, AxisValue)>;

/// The fits a sweep of `base` and `opt` makes, in order, and the
/// combinations it leaves out: those with too few control points for
/// their degree and junctions, and those whose settings a fit and the
/// project file refuse ([`SplineConfig::validated`],
/// [`OptimizationConfig::validated`]), such as a degree too low for the
/// continuity of their junctions: for an open sweep, step 1 of
/// [`Settings::keep_curve_valid`] compares the degree with the junctions
/// of its fewest sections alone (with Bézier the rule first compares it
/// with those of its largest section count).
pub fn sweep_fits(base: &SplineConfig, opt: &OptimizationConfig, axes: &[(Axis, Vec<AxisValue>)]) -> (Vec<Combination>, Vec<Combination>) {
    let _s = crate::perf::span("sweep_fits");
    combinations(axes).into_iter().partition(|combo| {
        let (c, o) = combination_configs(base, opt, combo);
        c.num_control_points >= c.minimum_control_points() && c.validated().is_ok() && o.validated().is_ok()
    })
}

/// The axis a sweep is drawn along: the one with the most values (the
/// first of those).
pub fn sweep_x_axis(axes: &[(Axis, Vec<AxisValue>)]) -> Option<Axis> {
    axes.iter().fold(None::<&(Axis, Vec<AxisValue>)>, |best, a| match best {
        Some(b) if b.1.len() >= a.1.len() => Some(b),
        _ => Some(a),
    })
    .map(|a| a.0)
}

/// Every combination of the axes in order.
pub fn combinations(axes: &[(Axis, Vec<AxisValue>)]) -> Vec<Vec<(Axis, AxisValue)>> {
    axes.iter().fold(vec![vec![]], |acc, (axis, values)| {
        acc.iter()
            .flat_map(|prefix| {
                values.iter().map(move |v| {
                    let mut c = prefix.clone();
                    c.push((*axis, *v));
                    c
                })
            })
            .collect()
    })
}

/// What the rules changed from `asked` (the user's change of `before`)
/// to `after`: a note per field, with the change that caused it. Bézier's
/// pairing of the degree and the count is what Bézier means, not an
/// adjustment, and gets no note.
fn adjustments(before: &Settings, asked: &Settings, after: &Settings) -> Vec<(&'static str, String)> {
    let changed = |a: &IntSweep, b: &IntSweep| a.value.value != b.value.value || a.active != b.active || (a.active && a.end.value != b.end.value);
    let asked_value = |a: &IntSweep, b: &IntSweep| if a.value.value != b.value.value || !a.active { a.value.value } else { a.end.value };
    let (degree_changed, count_changed) = (changed(&asked.degree, &before.degree), changed(&asked.control_points, &before.control_points));
    use crate::i18n::{count, t, tf, FluentValue};
    let cause = if asked.continuity != before.continuity {
        asked.continuity_spec().to_string()
    } else if degree_changed {
        tf("fitting-combo-degree", &[("value", FluentValue::from(asked_value(&asked.degree, &before.degree)))])
    } else if count_changed {
        tf("fitting-cause-control-points", &[("count", count(asked_value(&asked.control_points, &before.control_points)))])
    } else if changed(&asked.sections, &before.sections) {
        tf("fitting-cause-sections", &[("count", count(asked_value(&asked.sections, &before.sections)))])
    } else if asked.per_junction != before.per_junction {
        t("fitting-cause-junction-chain")
    } else if asked.bezier != before.bezier {
        "Bézier".to_string()
    } else if asked.optimizer != before.optimizer {
        match asked.optimizer {
            OptimizerType::VarPro => "VarPro LM",
            OptimizerType::DirectLsq => "Direct LSQ",
        }
        .to_string()
    } else {
        t("fitting-cause-these-settings")
    };
    // Raised or lowered, the value or the sweep's end.
    let moved = |from: usize, to: usize, end: bool, value: String| {
        let id = match (to > from, end) {
            (true, false) => "fitting-note-raised",
            (false, false) => "fitting-note-lowered",
            (true, true) => "fitting-note-raised-end",
            (false, true) => "fitting-note-lowered-end",
        };
        tf(id, &[("value", value.into()), ("cause", cause.as_str().into())])
    };
    let paired = |key: &str| after.bezier && ((key == "count" && degree_changed) || (key == "degree" && count_changed));
    let mut notes = Vec::new();
    let ints = [("degree", &asked.degree, &after.degree), ("count", &asked.control_points, &after.control_points), ("sections", &asked.sections, &after.sections)];
    for (key, a, b) in ints {
        if paired(key) {
            continue;
        }
        if a.value.value != b.value.value {
            notes.push((key, moved(a.value.value, b.value.value, false, b.value.value.to_string())));
        } else if a.active && b.active && a.end.value != b.end.value {
            notes.push((key, moved(a.end.value, b.end.value, true, b.end.value.to_string())));
        }
    }
    if asked.continuity != after.continuity {
        notes.push(("continuity", moved(asked.continuity.order, after.continuity.order, false, after.continuity_spec().to_string())));
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let s = Settings::default();
        assert_eq!((s.degree.value.value, s.control_points.value.value, s.sections.value.value, s.continuity.order), (5, 10, 2, 3));
        assert!(!s.continuity.geometric && s.auto_tolerance);
        assert_eq!(s.degree.end.max, 9);
        assert_eq!(s.spline_config().unwrap().junction_specs(), vec![Junction::C3]);
    }

    #[test]
    fn lowering_the_degree_lowers_the_continuity() {
        let mut s = Settings::default();
        let before = s.clone();
        s.degree.value.set(2);
        s.settle(&before);
        assert_eq!(s.continuity.order, 2);
        assert_eq!(s.degree.value.value, 2);
    }

    #[test]
    fn raising_continuity_raises_degree_and_count() {
        let mut s = Settings::default();
        let before = s.clone();
        s.degree.value.set(1);
        s.control_points.value.set(2);
        s.settle(&before);
        let before = s.clone();
        s.continuity.order = 3;
        s.settle(&before);
        assert_eq!(s.degree.value.value, 3);
        assert!(s.control_points.value.value >= 5);
    }

    /// Each adjustment of the rules is noted under its field, in the words
    /// of the change that caused it; the user's own change is not.
    #[test]
    fn adjustments_are_noted_with_their_cause() {
        let mut s = Settings::default();
        s.continuity = Junction::G3;
        let before = s.clone();
        s.degree.value.set(2);
        assert_eq!(s.settle_noting(&before), [("continuity", "Lowered to G2 for degree 2".to_string())]);
        let before = s.clone();
        s.control_points.value.set(2);
        let notes = s.settle_noting(&before);
        assert_eq!(notes, [("degree", "Lowered to 1 for 2 control points".to_string()), ("continuity", "Lowered to G0 for 2 control points".to_string())]);
        let before = s.clone();
        s.continuity.order = 3;
        let notes = s.settle_noting(&before);
        assert_eq!(notes[0], ("degree", "Raised to 3 for G3".to_string()));
        assert_eq!(notes[1].0, "count");
        assert!(notes[1].1.starts_with("Raised to ") && notes[1].1.ends_with(" for G3"), "{notes:?}");
        // Nothing adjusted, nothing noted.
        let before = s.clone();
        s.control_points.value.set(30);
        assert!(s.settle_noting(&before).is_empty());
        // Bézier pairs the count with the degree: that is no adjustment.
        let mut s = Settings::default();
        let before = s.clone();
        s.bezier = true;
        s.settle(&before);
        let before = s.clone();
        s.degree.value.set(7);
        assert!(s.settle_noting(&before).iter().all(|(k, _)| *k != "count"));
    }

    /// Restoring the defaults sets every field to its start value and turns
    /// every sweep off; the fields then hold the defaults, whatever the
    /// tolerance Auto derived, and any field changed no longer does.
    #[test]
    fn restoring_the_defaults() {
        let mut s = Settings::default();
        assert!(s.holds_defaults());
        let before = s.clone();
        s.tolerance_goal = true;
        s.auto_tolerance = false;
        s.tolerance = 3e-6;
        s.degree.value.set(4);
        s.continuity.order = 1;
        s.corners = false;
        s.smoothing.toggle(true);
        s.settle(&before);
        assert!(!s.holds_defaults());
        let before = s.clone();
        s.restore_defaults();
        s.settle(&before);
        let fresh = Settings::default();
        assert_eq!((s.degree.value.value, s.continuity.order, s.corners, s.tolerance_goal, s.auto_tolerance), (5, 3, true, false, true));
        assert_eq!((s.smoothing.value, s.tolerance), (fresh.smoothing.value, fresh.tolerance));
        assert!(!s.sweeping() && s.holds_defaults());
        // Auto's tolerance is the airfoil's, not a setting.
        s.tolerance = 2e-7;
        assert!(s.holds_defaults());
        for change in [|s: &mut Settings| s.knot_gap = 0.1, |s: &mut Settings| s.degree.toggle(true), |s: &mut Settings| s.auto_tolerance = false] {
            let mut t = Settings::default();
            change(&mut t);
            assert!(!t.holds_defaults(), "{:?}", t.values());
        }
    }

    #[test]
    fn tolerance_mode_stops_count_sweeps() {
        let mut s = Settings::default();
        s.control_points.toggle(true);
        assert_eq!(s.control_points.end.value, 20);
        let before = s.clone();
        s.tolerance_goal = true;
        s.settle(&before);
        assert!(!s.control_points.active && !s.control_points.allowed);
    }

    /// Every setting without limits, each other than its default, is kept
    /// between sessions and comes back by an undo (review finding 509).
    #[test]
    fn every_choice_is_kept_and_restored() {
        let defaults = Settings::default();
        let choices = Choices {
            optimizer: OptimizerType::DirectLsq,
            tolerance_goal: !defaults.tolerance_goal,
            auto_tolerance: !defaults.auto_tolerance,
            tolerance: 3e-5,
            tolerance_metric: ToleranceMetric::RmsDeviation,
            knot_placement: KnotPlacement::Free,
            parameterization: Parameterization::ArcLength,
            bezier: !defaults.bezier,
            continuity: Junction::G2,
            corners: !defaults.corners,
            per_junction: vec![Some(Junction::G1)],
            knot_gap: 0.125,
            optimize_junctions: !defaults.optimize_junctions,
        };
        let values = Values { choices: choices.clone(), ..defaults.values() };
        assert_eq!(Values::from_json(&values.to_json(), &defaults.values()), values);
        // A choice the rules leave as it is: the fit uses it all.
        let choices = Choices { optimizer: OptimizerType::VarPro, bezier: defaults.bezier, ..choices };
        let mut s = defaults.clone();
        s.restore(&Values { choices: choices.clone(), ..defaults.values() });
        assert_eq!(s.choices, choices);
    }

    #[test]
    fn values_are_kept_without_their_sweeps() {
        let defaults = Settings::default().values();
        let mut s = Settings::default();
        s.tolerance_goal = true;
        s.tolerance = 2e-6;
        s.smoothing.value = 1e-7;
        s.control_points.value.set(6);
        s.set_junction(0, Some(Junction::G2));
        s.smoothing.toggle(true);
        let before = s.clone();
        s.settle(&before);
        let kept = Values::from_json(&s.values().to_json(), &defaults);
        let mut t = Settings::default();
        t.restore(&kept);
        assert_eq!((t.tolerance_goal, t.tolerance, t.smoothing.value), (true, 2e-6, 1e-7));
        assert_eq!((t.control_points.value.value, t.junction_specs()), (6, vec![Junction::G2]));
        assert!(!t.sweeping());
        // Unreadable entries keep their defaults.
        let odd = serde_json::json!({"degree": "five", "bending_weight": -1.0, "optimizer": "gn-varpro", "knot_placement": "odd"});
        assert_eq!(Values::from_json(&odd, &defaults), defaults);
        // A smoothing kept before the weight measured the curve is not read.
        assert_eq!(Values::from_json(&serde_json::json!({"smoothing": 1e-3}), &defaults), defaults);
    }

    #[test]
    fn smoothing_stays_usable_in_tolerance_mode() {
        let mut s = Settings::default();
        s.smoothing.toggle(true);
        let before = s.clone();
        s.tolerance_goal = true;
        s.settle(&before);
        assert!(s.tolerance_mode());
        assert!(s.smoothing.active);
        assert!(s.view(false).smoothing_enabled);
        s.smoothing.value = 1e-7;
        assert_eq!(s.optimization_config().unwrap().smoothing_weight, 1e-7);
    }

    #[test]
    fn per_junction_minimums() {
        let mut s = Settings::default();
        s.sections.value.set(3);
        s.keep_curve_valid(Change::Sections);
        s.set_junction(0, Some(Junction::G3));
        s.set_junction(1, Some(Junction::C1));
        s.keep_curve_valid(Change::Other);
        assert_eq!(s.degree.value.min, 3);
        assert_eq!(s.control_points.value.min, 6);
    }

    #[test]
    fn float_sweep_values() {
        let mut f = FloatSweep::new(1e-3, 1e-3);
        f.toggle(true);
        assert_eq!((f.end, f.step), (1e-2, 1e-3));
        let v = f.values();
        assert_eq!(v.len(), 10);
        assert_eq!(v[2], 0.003);
    }

    /// A range of more steps than a whole number holds gives the most
    /// values a sweep has, from its smaller end up, as any wide range does.
    #[test]
    fn a_wide_sweep_has_a_thousand_values() {
        let mut f = FloatSweep::new(5e-12, 5e-12);
        f.toggle(true);
        for end in [0.1, 1e20, f64::MAX] {
            f.end = end;
            let v = f.values();
            assert_eq!((v.len(), v[0], v[1]), (1000, 5e-12, 1e-11), "to {end}");
        }
    }

    /// Turning a sweep off and on restores its last range, and a sweep
    /// that ended keeps its ranges (Logbook 7.1, remembered ranges); the
    /// first time, a sweep takes its default range.
    #[test]
    fn a_sweep_turned_on_again_has_its_last_range() {
        let mut s = Settings::default();
        s.control_points.toggle(true);
        assert_eq!(s.control_points.end.value, 20, "twice the value at first");
        s.control_points.end.set(40);
        s.smoothing.toggle(true);
        assert_eq!((s.smoothing.end, s.smoothing.step), (10.0 * 5e-12, 5e-12));
        s.smoothing.end = 3e-11;
        s.smoothing.step = 1e-11;
        s.control_points.toggle(false);
        s.smoothing.toggle(false);
        s.control_points.toggle(true);
        s.smoothing.toggle(true);
        assert_eq!(s.control_points.end.value, 40);
        assert_eq!((s.smoothing.end, s.smoothing.step), (3e-11, 1e-11));
        // A sweep that ended keeps its ranges for the next.
        s.degree.toggle(true);
        s.degree.end.set(7);
        s.stop_sweeps();
        assert!(!s.sweeping());
        s.degree.toggle(true);
        s.control_points.toggle(true);
        assert_eq!((s.degree.end.value, s.control_points.end.value), (7, 40));
        // Within the end's limits as they are now.
        s.control_points.toggle(false);
        s.control_points.set_min(45);
        s.control_points.toggle(true);
        assert_eq!(s.control_points.end.value, 45);
    }

    /// The junction chain sets one junction and keeps an entry for each: a
    /// new junction follows Continuity, as every one does that has no
    /// continuity of its own.
    #[test]
    fn the_junction_chain_keeps_one_entry_a_junction() {
        let mut s = Settings::default();
        s.continuity = Junction::G3;
        let change = |s: &mut Settings, f: &dyn Fn(&mut Settings)| {
            let before = s.clone();
            f(s);
            s.settle(&before);
        };
        assert_eq!(s.junction_specs(), [Junction::G3]);
        change(&mut s, &|s| s.sections.value.set(3));
        assert_eq!((s.junction_specs(), s.junction_overrides()), (vec![Junction::G3, Junction::G3], vec![false, false]));
        change(&mut s, &|s| s.set_junction(1, Some(Junction::C1)));
        assert_eq!(s.junction_overrides(), [false, true]);
        assert_eq!(s.spline_config().unwrap().junction_continuity, [Junction::G3, Junction::C1]);
        // Continuity lowered: the junction that follows it follows.
        change(&mut s, &|s| s.continuity.order = 2);
        assert_eq!(s.junction_specs(), [Junction::G2, Junction::C1]);
        // A fourth section: its junction takes Continuity.
        change(&mut s, &|s| s.sections.value.set(4));
        assert_eq!(s.junction_specs(), [Junction::G2, Junction::C1, Junction::G2]);
        assert!(s.spline_config().is_ok());
        // Back to Continuity: a run has no entries.
        change(&mut s, &|s| s.set_junction(1, None));
        assert_eq!(s.junction_overrides(), [false; 3]);
        assert!(s.spline_config().unwrap().junction_continuity.is_empty());
        // Two sections and a continuity of its own; one section has none.
        change(&mut s, &|s| s.sections.value.set(2));
        change(&mut s, &|s| s.set_junction(0, Some(Junction::G1)));
        assert_eq!(s.junction_specs(), [Junction::G1]);
        change(&mut s, &|s| s.sections.value.set(1));
        assert!(s.per_junction.is_empty() && s.junction_specs().is_empty());
        assert!(s.spline_config().is_ok());
        // The junction gone, its continuity is gone with it.
        change(&mut s, &|s| s.sections.value.set(2));
        assert_eq!((s.junction_specs(), s.junction_overrides()), (vec![Junction::G2], vec![false]));
    }

    /// A run's settings loaded give each junction the run's continuity, the
    /// optimizer alone changes no junction's own, and settings kept by a
    /// version before, a text with an entry for every junction, are read
    /// as a run's.
    #[test]
    fn the_junctions_own_continuity_is_kept_where_it_was_set() {
        let change = |s: &mut Settings, f: &dyn Fn(&mut Settings)| {
            let before = s.clone();
            f(s);
            s.settle(&before);
        };
        // A run of 3 sections, G3, with junction 2 at G2 ...
        let mut run = Settings::default();
        run.continuity = Junction::G3;
        change(&mut run, &|s| s.sections.value.set(3));
        change(&mut run, &|s| s.set_junction(1, Some(Junction::G2)));
        let (c, o) = (run.spline_config().unwrap(), run.optimization_config().unwrap());
        assert_eq!(c.junction_continuity, [Junction::G3, Junction::G2]);
        // ... loaded into fields of 2 sections at G2.
        let mut s = Settings::default();
        s.continuity = Junction::G3;
        change(&mut s, &|s| s.continuity.order = 2);
        assert_eq!((s.sections.value.value, s.continuity_spec()), (2, Junction::G2));
        change(&mut s, &|s| s.apply_configs(&c, &o));
        assert_eq!((s.junction_specs(), s.continuity_spec()), (vec![Junction::G3, Junction::G2], Junction::G3));
        assert_eq!(s.junction_overrides(), [false, true]);
        assert_eq!(s.spline_config().unwrap(), c);

        // Direct LSQ and back: a C3 junction stays C3.
        let mut s = Settings::default();
        s.continuity = Junction::G3;
        change(&mut s, &|s| s.sections.value.set(3));
        change(&mut s, &|s| s.set_junction(1, Some(Junction::C3)));
        change(&mut s, &|s| s.optimizer = OptimizerType::DirectLsq);
        assert_eq!((s.junction_specs(), s.junction_overrides()), (vec![Junction::C3, Junction::C3], vec![false, false]));
        change(&mut s, &|s| s.optimizer = OptimizerType::VarPro);
        assert_eq!((s.junction_specs(), s.junction_overrides()), (vec![Junction::G3, Junction::C3], vec![false, true]));
        // Sections changed under Direct LSQ: still one entry a junction.
        change(&mut s, &|s| s.optimizer = OptimizerType::DirectLsq);
        change(&mut s, &|s| s.sections.value.set(4));
        change(&mut s, &|s| s.optimizer = OptimizerType::VarPro);
        assert_eq!(s.junction_specs(), [Junction::G3, Junction::C3, Junction::G3]);
        assert!(s.spline_config().is_ok());

        // The text of a version before; an entry that is no continuity, and
        // one past the junctions, set nothing.
        for (text, specs, own) in [("G3, c1", [Junction::G3, Junction::C1], [false, true]), ("G9; G2 G1", [Junction::G3, Junction::G2], [false, true]), ("", [Junction::G3, Junction::G3], [false, false])] {
            let kept = serde_json::json!({"sections": 3, "geometric": true, "per_junction": text});
            let mut s = Settings::default();
            s.restore(&Values::from_json(&kept, &s.values()));
            assert_eq!((s.junction_specs(), s.junction_overrides()), (specs.to_vec(), own.to_vec()), "{text:?}");
        }
    }

    /// A sweep of the sections has junctions whichever of its ends is one
    /// section, so its steps of two and three sections optimize the
    /// junction positions (review finding 59).
    #[test]
    fn a_sections_sweep_from_one_optimizes_the_junctions_of_its_steps() {
        for (start, end) in [(1, 3), (3, 1)] {
            let mut s = Settings::default();
            s.optimize_junctions = true;
            s.sections.value.set(start);
            assert_eq!(s.has_junctions(), start > 1);
            s.sections.toggle(true);
            s.sections.end.set(end);
            assert!(s.has_junctions() && s.view(false).junction_controls_enabled, "{start} to {end}");
            let (base, opt) = (s.spline_config().unwrap(), s.optimization_config().unwrap());
            for combo in combinations(&sweep_axes(&s)) {
                let (c, o) = combination_configs(&base, &opt, &combo);
                assert!(o.optimize_le_position || c.num_sections == 1, "{start} to {end}: {combo:?}");
            }
        }
    }

    /// A run's settings load as they are, whatever limits the settings
    /// before them had: a junction set to C3 alone keeps the degree at 3 or
    /// more, and a run of degree 2 still loads as one (review finding 62).
    #[test]
    fn a_runs_settings_are_not_cut_by_the_limits_before_them() {
        let mut run = Settings::default();
        run.continuity = Junction::C1;
        run.degree.value.set(2);
        run.control_points.value.set(4);
        run.optimizer_changed();
        let (c, o) = (run.spline_config().unwrap(), run.optimization_config().unwrap());
        assert_eq!((c.degree, c.num_control_points), (2, 4));
        let mut s = Settings::default();
        s.continuity = Junction::C1;
        s.set_junction(0, Some(Junction::C3));
        s.optimizer_changed();
        assert_eq!((s.degree.value.min, s.control_points.value.min), (3, 5));
        s.apply_configs(&c, &o);
        assert_eq!(s.spline_config().unwrap(), c);
    }

    /// A junction set on its own keeps its continuity while Continuity
    /// passes through it, and follows Continuity again only when told to
    /// (review finding 67).
    #[test]
    fn a_junctions_own_continuity_stays_while_continuity_passes_it() {
        let mut s = Settings::default();
        let change = |s: &mut Settings, f: &dyn Fn(&mut Settings)| {
            let before = s.clone();
            f(s);
            s.settle(&before);
        };
        change(&mut s, &|s| s.set_junction(0, Some(Junction::C2)));
        for order in [2, 1, 2, 3] {
            change(&mut s, &|s| s.continuity.order = order);
            assert_eq!((s.junction_specs(), s.junction_overrides()), (vec![Junction::C2], vec![true]), "Continuity C{order}");
        }
        // Kept so by undo and between sessions, also where it equals Continuity.
        change(&mut s, &|s| s.continuity.order = 2);
        for kept in [s.values(), Values::from_json(&s.values().to_json(), &Settings::default().values())] {
            let mut again = Settings::default();
            again.restore(&kept);
            assert_eq!((again.continuity.order, again.junction_overrides()), (2, vec![true]));
        }
        change(&mut s, &|s| s.set_junction(0, None));
        change(&mut s, &|s| s.continuity.order = 1);
        assert_eq!((s.junction_specs(), s.junction_overrides()), (vec![Junction::C1], vec![false]));
    }

    /// The lowest degree is 1, also with every junction set to C0 or G0 on
    /// its own (review finding 70).
    #[test]
    fn the_degree_stays_above_zero_with_junctions_at_c0() {
        for spec in [Junction::C0, Junction::G0] {
            let mut s = Settings::default();
            for change in [|s: &mut Settings| s.set_junction(0, Some(Junction::C0)), |s: &mut Settings| s.degree.value.set(0)] {
                let before = s.clone();
                change(&mut s);
                s.settle(&before);
            }
            s.set_junction(0, Some(spec));
            assert_eq!(s.degree.value.value, 1);
            assert!(s.spline_config().is_ok());
        }
    }

    /// The notes and the axes in German: the cause in the note's own
    /// sentence, the log's column keys as they are.
    #[test]
    fn adjustments_are_noted_in_german() {
        let _de = crate::i18n::ThreadLocale::new(crate::i18n::Locale::De);
        let mut s = Settings::default();
        s.continuity = Junction::G3;
        let before = s.clone();
        s.degree.value.set(2);
        assert_eq!(s.settle_noting(&before), [("continuity", "Für Grad 2 auf G2 gesenkt".to_string())]);
        let before = s.clone();
        s.control_points.value.set(2);
        let notes = s.settle_noting(&before);
        assert_eq!(notes[0], ("degree", "Für 2 Kontrollpunkte auf 1 gesenkt".to_string()));
        assert_eq!((Axis::Smoothing.name(), Axis::Smoothing.in_sentence(), Axis::Smoothing.column()), ("Glättungsgewicht", "Glättungsgewicht", "Smoothing"));
        assert_eq!((Axis::ControlPoints.name(), Axis::ControlPoints.column()), ("Kontrollpunkte", "Control points"));
    }

    /// The combinations of a sweep are counted without listing them, as
    /// many as it lists, and an end of any size makes no list of its
    /// length (review finding 438).
    #[test]
    fn a_sweep_is_counted_as_it_is_listed() {
        let mut s = Settings::default();
        let count = |s: &Settings| {
            let axes = sweep_axes(s);
            let listed = combinations(&axes).len();
            assert_eq!(axes.iter().map(|(axis, _)| *axis).collect::<Vec<_>>(), swept(s));
            assert_eq!(s.sweep_too_many().is_some(), listed > MOST_COMBINATIONS, "{listed}");
            listed
        };
        assert_eq!(count(&s), 1);
        s.smoothing.toggle(true);
        s.smoothing.end = 1.0;
        assert_eq!(count(&s), 1000);
        s.control_points.toggle(true);
        s.control_points.end.set(19);
        assert_eq!(count(&s), 10_000, "10 to 19 control points");
        s.control_points.end.set(20);
        assert_eq!(count(&s), 11_000);
        s.bezier = true;
        s.smoothing.toggle(false);
        s.degree.toggle(true);
        assert_eq!(count(&s), 5, "degree 5 to 9, the count with it");
        let sweeps: [fn(&mut Settings) -> &mut IntSweep; 3] = [|s| &mut s.degree, |s| &mut s.control_points, |s| &mut s.sections];
        for sweep in sweeps {
            let mut s = Settings::default();
            s.control_points.toggle(true);
            sweep(&mut s).toggle(true);
            // The rules lift the end's limit, as beside a fixed count.
            s.settle(&Settings::default());
            let before = s.clone();
            sweep(&mut s).end.set(UNLIMITED);
            s.settle(&before);
            assert_eq!(sweep(&mut s).end.value, UNLIMITED);
            assert!(s.sweep_too_many().is_some());
        }
        // The most sections there are to list.
        let mut s = Settings::default();
        s.sections.value.set(1);
        s.sections.toggle(true);
        s.sections.end.set(MOST_COMBINATIONS);
        let (fits, _) = sweep_fits(&s.spline_config().unwrap(), &s.optimization_config().unwrap(), &sweep_axes(&s));
        assert_eq!(fits.len(), MOST_COMBINATIONS);
    }

    #[test]
    fn sweep_combinations() {
        let mut s = Settings::default();
        s.degree.toggle(true);
        s.degree.end.set(6);
        s.control_points.toggle(true);
        s.control_points.end.set(s.control_points.value.value + 1);
        let axes = sweep_axes(&s);
        assert_eq!(combinations(&axes).len(), 4);
    }
}

#[cfg(test)]
mod bezier_tests {
    use super::*;

    /// A change made as the sidebar makes it: the rules run for what changed.
    fn change(s: &mut Settings, f: impl FnOnce(&mut Settings)) {
        let before = s.clone();
        f(s);
        s.settle(&before);
    }

    fn pair(s: &Settings) -> (usize, usize) {
        (s.degree.value.value, s.control_points.value.value)
    }

    /// Bezier: the control points are one more than the degree, whichever
    /// of the two is set, and the settings stay fittable.
    #[test]
    fn bezier_keeps_degree_and_count_together() {
        let mut s = Settings::default();
        assert_eq!((pair(&s), s.bezier), ((5, 10), false));
        // Switched on, the count follows the degree.
        change(&mut s, |s| s.bezier = true);
        assert_eq!(pair(&s), (5, 6));
        change(&mut s, |s| s.degree.value.set(7));
        assert_eq!(pair(&s), (7, 8));
        change(&mut s, |s| s.control_points.value.set(10));
        assert_eq!(pair(&s), (9, 10));
        let config = s.spline_config().unwrap();
        assert!(config.bezier && config.num_control_points == config.degree + 1 && config.minimum_control_points() <= 10);
        // A degree too low for the continuity lowers the continuity, as
        // without Bezier; a continuity set higher raises the degree.
        // (Three control points have room for a tangent at the junction.)
        change(&mut s, |s| s.degree.value.set(2));
        assert_eq!((pair(&s), s.continuity.order), ((2, 3), 1));
        assert!(s.spline_config().is_ok());
        change(&mut s, |s| s.continuity.order = 3);
        let (degree, count) = pair(&s);
        assert!(degree >= 3 && count == degree + 1 && s.continuity.order == 3, "{degree} {count}");
        assert!(s.spline_config().unwrap().minimum_control_points() <= count);
        // More sections with their junctions: still one more than the degree.
        change(&mut s, |s| s.sections.value.set(4));
        assert_eq!(pair(&s).1, pair(&s).0 + 1);
        assert!(s.spline_config().is_ok());
        // Switched off, both stay as they are and are set apart again.
        change(&mut s, |s| s.bezier = false);
        let kept = pair(&s);
        change(&mut s, |s| s.control_points.value.set(30));
        assert_eq!(pair(&s), (kept.0, 30));
    }

    /// A sweep of the degree is a sweep of the count: one axis, each of its
    /// fits Bezier. A tolerance search goes through the degrees itself.
    #[test]
    fn bezier_sweeps_degree_and_count_as_one() {
        let mut s = Settings::default();
        change(&mut s, |s| s.bezier = true);
        change(&mut s, |s| {
            s.degree.toggle(true);
            s.degree.end.set(9);
        });
        assert!(s.control_points.active);
        assert_eq!((s.degree.values(), s.control_points.values()), ((5..=9).collect::<Vec<_>>(), (6..=10).collect::<Vec<_>>()));
        let axes = sweep_axes(&s);
        assert_eq!(axes.iter().map(|a| a.0).collect::<Vec<_>>(), [Axis::Degree]);
        let (base, opt) = (s.spline_config().unwrap(), s.optimization_config().unwrap());
        for combo in combinations(&axes) {
            let (c, _) = combination_configs(&base, &opt, &combo);
            assert!(c.bezier && c.num_control_points == c.degree + 1 && c.clone().validated().is_ok(), "{c:?}");
        }
        // Swept from the count's side: the same.
        change(&mut s, |s| s.control_points.end.set(12));
        assert_eq!(s.degree.end.value, 11);
        change(&mut s, |s| s.control_points.toggle(false));
        assert!(!s.degree.active && !s.sweeping());
        // In tolerance mode neither sweeps.
        change(&mut s, |s| s.tolerance_goal = true);
        assert!(!s.degree.allowed && !s.control_points.allowed);
        change(&mut s, |s| s.bezier = false);
        assert!(s.degree.allowed && !s.control_points.allowed);
    }

    /// The choice is kept between sessions, undone and redone, and comes
    /// back with a run's settings.
    #[test]
    fn bezier_is_kept_and_applied() {
        let mut s = Settings::default();
        change(&mut s, |s| s.bezier = true);
        let values = s.values();
        let kept = Values::from_json(&values.to_json(), &Settings::default().values());
        let mut again = Settings::default();
        again.restore(&kept);
        assert_eq!((again.bezier, pair(&again)), (true, (5, 6)));
        // A file from before the setting: off.
        let mut old = values.to_json();
        old.as_object_mut().unwrap().remove("bezier");
        assert!(!Values::from_json(&old, &Settings::default().values()).choices.bezier);
        let mut plain = Settings::default();
        plain.restore(&Settings::default().values());
        assert_eq!((plain.bezier, pair(&plain)), (false, (5, 10)));
    }

    /// The degree of an open sweep with Bézier: the rule compares it with
    /// the junctions of the sweep's largest section count first, so a
    /// sweep of the sections from 1 to 2 at C3 raises it to a degree that
    /// two sections take, and no combination is left out for its degree.
    /// (Without Bézier, step 1 compares it with the junctions of the
    /// fewest sections alone, and steps of two sections whose degree is
    /// too low for C3 are left out:
    /// `ui_tests::a_sweep_leaves_out_settings_a_fit_refuses`.)
    #[test]
    fn a_bezier_sweep_raises_the_degree_for_its_largest_section_count() {
        let mut s = Settings::default();
        change(&mut s, |s| s.bezier = true);
        change(&mut s, |s| s.sections.value.set(1));
        change(&mut s, |s| s.degree.value.set(2));
        change(&mut s, |s| {
            s.degree.toggle(true);
            s.degree.end.set(3);
        });
        assert!(s.control_points.active, "an open sweep");
        assert_eq!((s.continuity.order, s.degree.values()), (3, vec![2, 3]), "one section has no junction");
        change(&mut s, |s| {
            s.sections.toggle(true);
            s.sections.end.set(2);
        });
        assert_eq!((s.continuity.order, s.degree.values(), s.sections.values()), (3, vec![4], vec![1, 2]));
        let (fits, left_out) = sweep_fits(&s.spline_config().unwrap(), &s.optimization_config().unwrap(), &sweep_axes(&s));
        assert_eq!((fits.len(), left_out.len()), (2, 0));
    }
}
