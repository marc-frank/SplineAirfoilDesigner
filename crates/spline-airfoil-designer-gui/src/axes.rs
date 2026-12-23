//! Plot axes as the Python version drew them (pyqtgraph 0.13): where the
//! ticks go, which of them get labels, how the labels read and how strong
//! each level of the grid is.
//!
//! An axis has up to three tick levels: major, minor and extra. Every level
//! draws a grid line, fainter for lower levels and denser ticks; labels are
//! drawn level by level while they fill little enough of the axis.

/// One level of ticks: its spacing (`None` for the minor ticks of a log
/// axis) and values.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    pub spacing: Option<f64>,
    pub values: Vec<f64>,
}

/// Major, minor and extra tick spacings for a range shown on `size` pixels.
pub fn tick_spacing(min: f64, max: f64, size: f64) -> Vec<f64> {
    let dif = (max - min).abs();
    if dif == 0.0 || !dif.is_finite() || size <= 0.0 {
        return vec![];
    }
    // Axes longer than 300 px show more than the least number of major ticks.
    let intervals = (2.25 * (size / 300.0).sqrt()).max(2.25);
    let major_max = dif / intervals;
    let mut p10 = 10f64.powf(major_max.log10().floor() - 1.0);
    let major_factor = if 100.0 * p10 <= major_max {
        p10 *= 10.0;
        10.0
    } else {
        *[50.0, 20.0, 10.0].iter().find(|&&f| f * p10 <= major_max).unwrap_or(&10.0)
    };
    let major = major_factor * p10;
    // No more than one minor tick per two pixels.
    let min_spacing = 2.0 * dif / size;
    let trials: &[f64] = if major_factor == 10.0 { &[5.0, 10.0] } else { &[10.0, 20.0, 50.0] };
    let minor = trials.iter().map(|f| f * p10).find(|&m| m >= min_spacing).unwrap_or(trials[trials.len() - 1] * p10);
    let mut levels = vec![major, minor];
    let extra_trials: &[f64] = match major_factor as i64 {
        10 => &[1.0, 2.0, 5.0, 10.0],
        20 => &[2.0, 5.0, 10.0, 20.0],
        _ => &[5.0, 10.0, 50.0],
    };
    let extra = extra_trials.iter().map(|f| f * p10).find(|&e| e >= min_spacing || e == minor).unwrap_or(minor);
    if extra < minor {
        levels.push(extra);
    }
    levels
}

/// Tick levels of a linear or log axis (log: the range is in decades).
pub fn tick_values(min: f64, max: f64, size: f64, log: bool) -> Vec<Level> {
    let (min, max) = if min <= max { (min, max) } else { (max, min) };
    let mut seen: Vec<f64> = Vec::new();
    let mut levels = Vec::new();
    for spacing in tick_spacing(min, max, size) {
        let start = (min / spacing).ceil() * spacing;
        let count = ((max - start) / spacing).floor() as i64 + 1;
        let values: Vec<f64> = (0..count.max(0))
            .map(|k| k as f64 * spacing + start)
            .filter(|v| !seen.iter().any(|s| (s - v).abs() <= spacing * 0.01))
            .collect();
        seen.extend(&values);
        levels.push(Level { spacing: Some(spacing), values });
    }
    if !log {
        return levels;
    }
    // A log axis has levels of whole decades. Where one level says them
    // all, the multiples 2 and 5 between them are the next and the others
    // the last; with no power of ten in view, every multiple is of the first.
    let mut kept: Vec<Level> = levels.into_iter().filter(|l| l.spacing.is_some_and(|s| s >= 1.0)).collect();
    let mut multiples = Vec::new();
    for decade in (min.floor() as i64)..(max.ceil() as i64) {
        for k in 1..10 {
            let v = decade as f64 + (k as f64).log10();
            if v > min && v < max {
                multiples.push(v);
            }
        }
    }
    let (powers, between): (Vec<f64>, Vec<f64>) = multiples.iter().partition(|v| is_power_of_ten(**v));
    if powers.is_empty() {
        return vec![Level { spacing: None, values: multiples }];
    }
    if kept.is_empty() {
        kept.push(Level { spacing: Some(1.0), values: powers });
    }
    if kept.len() == 1 {
        let (coarse, fine) = between.into_iter().partition(|v| is_2_or_5(*v));
        kept.extend([coarse, fine].map(|values| Level { spacing: None, values }));
    }
    kept
}

/// Whether `v`, in decades, is a power of ten.
fn is_power_of_ten(v: f64) -> bool {
    (v - v.round()).abs() < 1e-9
}

/// Whether `v`, in decades, is 2 or 5 times a power of ten.
fn is_2_or_5(v: f64) -> bool {
    [2.0f64, 5.0].iter().any(|k| is_power_of_ten(v - k.log10()))
}

/// The levels of an axis whose values are whole numbers (control points,
/// sections): no ticks between them, and one at every whole number in view
/// when every level is finer than that.
pub fn whole_number_levels(levels: Vec<Level>, min: f64, max: f64) -> Vec<Level> {
    // Spacings are 1, 2 or 5 times a power of ten: from 1 up they are whole.
    let mut kept: Vec<Level> = levels.into_iter().filter(|l| l.spacing.is_some_and(|s| s >= 1.0 - 1e-9)).collect();
    if kept.is_empty() {
        let (min, max) = if min <= max { (min, max) } else { (max, min) };
        let values = ((min.ceil() as i64)..=(max.floor() as i64)).map(|v| v as f64).collect();
        kept.push(Level { spacing: Some(1.0), values });
    }
    kept
}

const SUPERSCRIPT: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];

/// `%g` of C with `digits` significant digits.
fn g(v: f64, digits: usize) -> String {
    spline_airfoil_designer::formatting::format_spec(v, &format!(".{digits}g"))
}

/// `10ⁿ` in superscript digits.
fn power_of_ten(n: i64) -> String {
    let sign = if n < 0 { "⁻" } else { "" };
    let digits: String = n.unsigned_abs().to_string().chars().map(|c| SUPERSCRIPT[c.to_digit(10).unwrap_or(0) as usize]).collect();
    format!("10{sign}{digits}")
}

/// The labels of a log axis's levels, whose values are in decades; empty
/// for a value without one. Where two powers of ten or more have room for
/// their labels (`fits`, of a value and its label) they are labelled alone;
/// where one has, the multiples 2 and 5 are too, and where none has, every
/// value. The axis has one style of label: where any would take the
/// exponent form ("10⁻⁵"), all do ("10⁻⁴", not "0.0001").
pub fn log_labels(levels: &[Level], fits: impl Fn(f64, &str) -> bool) -> Vec<Vec<String>> {
    let values = || levels.iter().flat_map(|l| l.values.iter().copied());
    let labelled_powers = values().filter(|&v| is_power_of_ten(v) && fits(v, &in_powers(v))).count();
    let labelled = |v: f64| match labelled_powers {
        0 => true,
        1 => is_power_of_ten(v) || is_2_or_5(v),
        _ => is_power_of_ten(v),
    };
    let plain = |v: f64| g(10f64.powf(v), 1);
    let powers = values().any(|v| labelled(v) && plain(v).contains('e'));
    let label = |v: f64| match (labelled(v), powers) {
        (false, _) => String::new(),
        (true, true) => in_powers(v),
        (true, false) => plain(v).replace('.', &spline_airfoil_designer::formatting::decimal_point().to_string()),
    };
    levels.iter().map(|l| l.values.iter().map(|&v| label(v)).collect()).collect()
}

/// `v` decades as a power of ten and the one digit on it.
fn in_powers(v: f64) -> String {
    let mut n = (v + 1e-9).floor() as i64;
    let mut mantissa = g(10f64.powf(v - n as f64), 1);
    if mantissa == "10" {
        (mantissa, n) = ("1".to_string(), n + 1);
    }
    let lead = if mantissa == "1" { String::new() } else { format!("{mantissa}·") };
    format!("{lead}{}", power_of_ten(n))
}

/// The digits before and after the decimal point of a label up to which a
/// linear axis writes its labels out.
const LINEAR_DIGITS: i32 = 9;

/// The labels of a linear axis's levels, with the display decimal point,
/// written one way on the whole axis: with the decimals of their level's
/// step, or, where the largest value with those of the first level's step
/// would take more than `LINEAR_DIGITS` digits, all in the exponent form,
/// with the digits that tell neighbours apart. Zero is "0" either way.
pub fn linear_labels(levels: &[Level]) -> Vec<Vec<String>> {
    let decade = |v: f64| (v.abs().log10() + 1e-9).floor() as i32;
    let decimals = |step: f64| (-decade(step)).max(0);
    let step_of = |level: &Level| level.spacing.unwrap_or(1.0);
    let largest = levels.iter().flat_map(|l| &l.values).fold(0.0f64, |m, v| m.max(v.abs()));
    let written_out = largest == 0.0 || decade(largest).max(0) + 1 + levels.first().map_or(0, |l| decimals(step_of(l))) <= LINEAR_DIGITS;
    let point = spline_airfoil_designer::formatting::decimal_point().to_string();
    let label = |v: f64, step: f64| {
        // A tick at zero may miss it by the rounding of the steps to it.
        if v.abs() < 1e-6 * step {
            return "0".to_string();
        }
        let text = match written_out {
            true => format!("{v:.*}", decimals(step) as usize),
            false => spline_airfoil_designer::formatting::format_spec(v, &format!(".{}e", (decade(v) - decade(step)).max(0))),
        };
        text.replace('.', &point)
    };
    levels.iter().map(|l| l.values.iter().map(|&v| label(v, step_of(l))).collect()).collect()
}

/// Which levels get labels: each level after the first only while the
/// labels so far (and its own) fill little of the axis. `labels` are, per
/// level, each label's extent along the axis and whether it fits on the
/// axis (labels that do not are measured but not drawn, and the limits
/// count only drawn ones).
pub fn labelled_levels(labels: &[Vec<(f32, bool)>], length: f32) -> usize {
    const FILL_LIMITS: [(usize, f32); 4] = [(0, 0.8), (2, 0.6), (4, 0.4), (6, 0.2)];
    let mut total = 0.0;
    let mut drawn = 0;
    for (i, level) in labels.iter().enumerate().take(3) {
        total += level.iter().map(|l| l.0).sum::<f32>();
        if i > 0 {
            let ratio = total / length;
            if FILL_LIMITS.iter().any(|&(n, limit)| drawn >= n && ratio >= limit) {
                return i;
            }
        }
        drawn += level.iter().filter(|l| l.1).count();
    }
    labels.len().min(3)
}

/// The stretches of an axis its labels take. Labels are offered in the
/// order they matter: one closer than the gap to a label already placed is
/// left out.
pub struct Taken {
    gap: f32,
    stretches: Vec<(f32, f32)>,
}

impl Taken {
    /// Nothing yet, of labels at least `gap` apart.
    pub fn new(gap: f32) -> Self {
        Taken { gap, stretches: Vec::new() }
    }

    /// Whether a label from `from` to `to` keeps clear of those placed.
    pub fn clear(&self, from: f32, to: f32) -> bool {
        self.stretches.iter().all(|&(a, b)| to + self.gap <= a || from >= b + self.gap)
    }

    /// Places a label from `from` to `to` where it keeps clear of those
    /// placed; returns whether it does.
    pub fn place(&mut self, from: f32, to: f32) -> bool {
        let clear = self.clear(from, to);
        if clear {
            self.stretches.push((from, to));
        }
        clear
    }
}

/// The space an axis keeps for its tick labels: it grows to the widest
/// label and shrinks only when that is 10 px narrower.
pub fn text_space(current: f32, measured: f32) -> f32 {
    if measured > current || measured < current - 10.0 {
        measured
    } else {
        current
    }
}

/// A range with `pad` of its width added on each side; a zero range is
/// one unit wide (as a view with no earlier range).
pub fn padded(min: f64, max: f64, pad: f64) -> (f64, f64) {
    if min == max {
        return (min - 0.5, max + 0.5);
    }
    let d = (max - min) * pad;
    (min - d, max + d)
}

/// The padding of an automatic range on an axis of `pixels`.
pub fn auto_padding(pixels: f64) -> f64 {
    if pixels <= 0.0 {
        return 0.02;
    }
    (1.0 / pixels.sqrt()).clamp(0.02, 0.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacings_follow_pyqtgraph() {
        // The airfoil plot's y axis: 0.2, 0.1 and 0.02 (measured in the
        // Python window's grid).
        let s = tick_spacing(-0.565, 0.565, 430.0);
        assert!((s[0] - 0.2).abs() < 1e-12 && (s[1] - 0.1).abs() < 1e-12 && (s[2] - 0.02).abs() < 1e-12, "{s:?}");
        // Iterations 0..33: 10, 5 and 1.
        let s = tick_spacing(-1.6, 34.6, 420.0);
        assert_eq!(s, vec![10.0, 5.0, 1.0]);
    }

    fn linear(values: &[f64], step: f64) -> Vec<String> {
        linear_labels(&[Level { spacing: Some(step), values: values.to_vec() }]).concat()
    }

    fn log(values: &[f64], room: bool) -> Vec<String> {
        log_labels(&[Level { spacing: None, values: values.to_vec() }], |_, _| room).concat()
    }

    /// A linear axis writes its labels with the decimals of its step while
    /// that takes nine digits, else all with an exponent.
    #[test]
    fn a_linear_axis_has_one_style_of_label() {
        assert_eq!(linear(&[0.0, 0.2, 1.0], 0.2), ["0", "0.2", "1.0"]);
        assert_eq!(linear(&[-0.5], 0.1), ["-0.5"]);
        assert_eq!(linear(&[5.0, 10.0], 5.0), ["5", "10"]);
        assert_eq!(linear(&[12000.0, 12000.05, 12000.1], 0.05), ["12000.00", "12000.05", "12000.10"]);
        assert_eq!(linear(&[-5e-5, 1e-20, 5e-5, 1e-4], 5e-5), ["-0.00005", "0", "0.00005", "0.00010"]);
        assert_eq!(linear(&[-5e-10, 0.0, 5e-10, 1e-9], 5e-10), ["-5e-10", "0", "5e-10", "1.0e-09"]);
        assert_eq!(linear(&[9.8e9, 1e10, 1.02e10], 2e8), ["9.8e+09", "1.00e+10", "1.02e+10"]);
        // The finer level has the decimals of its own step.
        let levels = [Level { spacing: Some(1.0), values: vec![1.0, 2.0] }, Level { spacing: Some(0.5), values: vec![1.5] }];
        assert_eq!(linear_labels(&levels).concat(), ["1", "2", "1.5"]);
    }

    /// A log axis from 1 down to 10⁻⁵ writes every decade as a power of
    /// ten, not "0.0001" beside "10⁻⁵"; one whose labels all read plainly
    /// keeps them so.
    #[test]
    fn a_log_axis_has_one_style_of_label() {
        let decades: Vec<f64> = (-5..=1).map(f64::from).collect();
        assert_eq!(log(&decades, true), ["10⁻⁵", "10⁻⁴", "10⁻³", "10⁻²", "10⁻¹", "10⁰", "10¹"]);
        assert_eq!(log(&[2f64.log10() - 5.0, 5f64.log10() - 4.0, 9f64.log10() - 3.0], false), ["2·10⁻⁵", "5·10⁻⁴", "9·10⁻³"]);
        assert_eq!(log(&[-2.0, -1.0, 0.0], true), ["0.01", "0.1", "1"]);
        // A multiple between the powers is not labelled where two of them
        // are, so it does not decide the style.
        assert_eq!(log(&[-2.0, -1.0, 2f64.log10() - 5.0], true), ["0.01", "0.1", ""]);
    }

    /// Beside one power of ten its 2 and 5 are labelled, and every multiple
    /// where no power has room for its label.
    #[test]
    fn a_log_axis_labels_multiples_beside_a_lone_power() {
        let values = [-3.0, 2f64.log10() - 3.0, 3f64.log10() - 3.0, 5f64.log10() - 3.0];
        assert_eq!(log(&values, true), ["0.001", "0.002", "", "0.005"]);
        assert_eq!(log(&values, false), ["0.001", "0.002", "0.003", "0.005"]);
    }

    /// The whole decades are the first level, their 2 and 5 the second and
    /// the other multiples the third; without a power of ten in view the
    /// multiples are one level.
    #[test]
    fn log_axes_add_the_multiples() {
        let levels = tick_values(-6.1, -4.6, 70.0, true);
        let counts: Vec<usize> = levels.iter().map(|l| l.values.len()).collect();
        // 10⁻⁶ and 10⁻⁵; 2, 5 and 20 times 10⁻⁶; the rest from 0.8 to 25.
        assert_eq!(counts, [2, 3, 8], "{levels:?}");
        assert_eq!(levels[0].values, [-6.0, -5.0]);
        assert_eq!(tick_values(-3.8, -3.2, 70.0, true).len(), 1);
    }

    /// An empty plot's x axis (0 to 1): the labels at the ends do not fit,
    /// so the 0.1 steps are labelled too, as in the Python window.
    #[test]
    fn labels_that_do_not_fit_do_not_crowd() {
        let major: Vec<(f32, bool)> = (0..6).map(|i| (14.0, i > 0 && i < 5)).collect();
        let minor = vec![(14.0, true); 5];
        assert_eq!(labelled_levels(&[major.clone(), minor.clone(), vec![(20.0, true); 40]], 415.0), 2);
        let all_fit: Vec<(f32, bool)> = major.iter().map(|m| (m.0, true)).collect();
        assert_eq!(labelled_levels(&[all_fit, minor, vec![(20.0, true); 40]], 415.0), 1);
    }

    /// A label gives way to those placed before it, on either side of them,
    /// where it is closer than the gap; one exactly the gap away stays, and
    /// one left out takes no room.
    #[test]
    fn a_label_gives_way_to_those_placed() {
        let mut taken = Taken::new(6.0);
        assert!(taken.place(100.0, 120.0));
        assert!(!taken.place(125.0, 140.0) && !taken.place(80.0, 95.0) && !taken.place(105.0, 110.0) && !taken.place(90.0, 130.0));
        assert!(taken.place(126.0, 140.0) && taken.place(80.0, 94.0));
        assert!(!taken.clear(145.0, 145.0) && taken.clear(146.0, 146.0));
        let mut touching = Taken::new(0.0);
        assert!(touching.place(0.0, 10.0) && touching.place(10.0, 20.0) && !touching.place(19.0, 30.0));
    }

    #[test]
    fn whole_number_axes_tick_only_whole_numbers() {
        // 25 to 26 on 400 px would tick every 0.2.
        let levels = whole_number_levels(tick_values(24.95, 26.05, 400.0, false), 24.95, 26.05);
        assert_eq!(levels.len(), 1);
        assert_eq!(levels[0].values, vec![25.0, 26.0]);
        assert_eq!(linear_labels(&levels).concat(), ["25", "26"]);
        // A wide range keeps its whole-number levels as they are.
        let wide = tick_values(0.0, 60.0, 400.0, false);
        let kept = whole_number_levels(wide.clone(), 0.0, 60.0);
        assert!(kept.iter().all(|l| l.values.iter().all(|v| v.fract() == 0.0)));
        assert_eq!(kept[0].values, wide[0].values);
    }

    #[test]
    fn single_values_get_a_unit_range() {
        assert_eq!(padded(25.0, 25.0, 0.05), (24.5, 25.5));
    }
}
