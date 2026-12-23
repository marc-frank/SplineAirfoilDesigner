//! Display formatting of numbers, durations, counts and file names.
//!
//! Texts shown to the user use the display decimal point, which the GUI
//! takes from the system locale; files never do.

use std::sync::atomic::{AtomicBool, Ordering};

use bspline_varpro::numfmt;

static DECIMAL_COMMA: AtomicBool = AtomicBool::new(false);

/// A whole number as a message argument, written as `{n}` writes it, every
/// digit, also beyond the 53 bits a float holds (a number read from a file
/// may be as large as any); one a float holds exactly also selects the
/// plural form.
pub fn whole(n: u64) -> crate::i18n::FluentValue<'static> {
    if n < 1 << 53 {
        crate::i18n::FluentValue::from(n as f64)
    } else {
        crate::i18n::FluentValue::from(n.to_string())
    }
}

/// Sets the display decimal point (`.` or `,`).
pub fn set_decimal_point(point: char) {
    DECIMAL_COMMA.store(point == ',', Ordering::Relaxed);
}

/// The display decimal point.
pub fn decimal_point() -> char {
    if DECIMAL_COMMA.load(Ordering::Relaxed) {
        ','
    } else {
        '.'
    }
}

/// A number in a format spec (`.2e`, `.6f`, `.4g`, `g`, ...) with the
/// display decimal point.
pub fn number(v: f64, spec: &str) -> String {
    let text = format_spec(v, spec);
    if decimal_point() == ',' {
        text.replace('.', ",")
    } else {
        text
    }
}

/// A number with as few digits as say it exactly, and the display decimal
/// point.
pub fn shortest(v: f64) -> String {
    numfmt::shortest(v).replace('.', &decimal_point().to_string())
}

/// A number in a format spec: `.Ne`, `.Nf`, `.Ng` or `g`.
pub fn format_spec(v: f64, spec: &str) -> String {
    let (precision, kind) = spec.split_at(spec.len() - 1);
    let precision: Option<usize> = precision.strip_prefix('.').and_then(|p| p.parse().ok());
    match kind {
        "e" => numfmt::exponent(v, precision.unwrap_or(6)),
        "f" => numfmt::fixed(v, precision.unwrap_or(6)),
        "g" => numfmt::general(v, precision.unwrap_or(6)),
        _ => panic!("unsupported format spec {spec:?}"),
    }
}

/// A number with `decimals` decimals and the display decimal point; one that
/// is nothing at those decimals is written without the sign its rounding
/// left it ("0.0", never "-0.0"). For what may lie on either side of zero:
/// a coordinate, a camber, a place on the chord.
pub fn fixed(v: f64, decimals: usize) -> String {
    let text = number(v, &format!(".{decimals}f"));
    let nothing = text.starts_with('-') && text[1..].chars().all(|c| !c.is_ascii_digit() || c == '0');
    if nothing && v.is_finite() { text[1..].to_string() } else { text }
}

/// An error value: exponent notation when small or large, else six decimals.
pub fn format_error(v: f64) -> String {
    if !v.is_finite() {
        return numfmt::shortest(v);
    }
    if (v != 0.0 && v.abs() < 1e-3) || v.abs() >= 1e4 {
        number(v, ".3e")
    } else {
        number(v, ".6f")
    }
}

/// A duration: `123 µs`, `456 ms`, `12.34 s`, `2m 3s`, `1h 2m 3s`.
pub fn format_duration(seconds: f64) -> String {
    if seconds < 1e-3 {
        format!("{:.0} µs", seconds * 1e6)
    } else if seconds < 1.0 {
        format!("{:.0} ms", seconds * 1e3)
    } else if seconds < 60.0 {
        number(seconds, ".2f") + " s"
    } else {
        let minutes = (seconds / 60.0).floor();
        let rest = seconds - 60.0 * minutes;
        if minutes < 60.0 {
            format!("{}m {}s", minutes as u64, rest as u64)
        } else {
            let (h, m) = (minutes as u64 / 60, minutes as u64 % 60);
            format!("{h}h {m}m {}s", rest as u64)
        }
    }
}

/// A count with thousands separators, `12,407`: `.` where the decimal point
/// is a comma, else `,`. In a message a count goes in as
/// [`crate::i18n::count`], which shows it so.
pub fn grouped(n: usize) -> String {
    let separator = if decimal_point() == ',' { '.' } else { ',' };
    let digits = n.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(separator);
        }
        grouped.push(c);
    }
    grouped
}

/// Control points per section as one text: the count where every section
/// has it ("25"), else each section's, from the start of the outline on
/// ("13, 12": a section at a corner of the data takes of the count what its
/// points determine).
pub fn section_counts(counts: &[usize]) -> String {
    match counts {
        [first, ..] if counts.iter().all(|c| c == first) => first.to_string(),
        _ => counts.iter().map(usize::to_string).collect::<Vec<_>>().join(", "),
    }
}

/// `text` on one line without tabs: each run of control characters and of
/// the other line breaks ([`crate::io::split_lines`]) is one space. A name is read so, whatever holds it (a pasted text, a file, a
/// project): in a row copied for a spreadsheet a tab would begin the next
/// cell, and in an airfoil file a line break the next line.
pub fn one_line(text: &str) -> String {
    let mut line = String::with_capacity(text.len());
    let mut in_run = false;
    for c in text.chars() {
        let gap = c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
        if !gap {
            line.push(c);
        } else if !in_run {
            line.push(' ');
        }
        in_run = gap;
    }
    line
}

/// Cells as a row of tab separated text, which pastes into a spreadsheet as
/// these cells, whatever they hold ([`one_line`]).
pub fn tab_row<S: AsRef<str>>(cells: impl IntoIterator<Item = S>) -> String {
    cells.into_iter().map(|cell| one_line(cell.as_ref())).collect::<Vec<_>>().join("\t")
}

/// Every character outside `A-Z a-z 0-9 - _ .` becomes `_`.
pub fn sanitize_filename(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect()
}

/// A name usable as a file stem: characters Windows forbids become `_`,
/// surrounding spaces and trailing dots go; empty gives `default`.
pub fn file_stem(s: &str, default: &str) -> String {
    let replaced: String = s.chars().map(|c| if "<>:\"/\\|?*".contains(c) || (c as u32) < 32 { '_' } else { c }).collect();
    let stem = replaced.trim().trim_end_matches(['.', ' ']);
    if stem.is_empty() {
        default.to_string()
    } else {
        stem.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acceptance_examples() {
        assert_eq!(format_error(0.0000123), "1.230e-05");
        assert_eq!(format_error(0.00456), "0.004560");
        assert_eq!(format_error(12345.6), "1.235e+04");
        assert_eq!(format_duration(0.000123), "123 µs");
        assert_eq!(format_duration(0.456), "456 ms");
        assert_eq!(format_duration(12.34), "12.34 s");
        assert_eq!(format_duration(123.4), "2m 3s");
        assert_eq!(format_duration(3723.0), "1h 2m 3s");
        assert_eq!(sanitize_filename("a b/c"), "a_b_c");
        assert_eq!(file_stem("NACA 2412 t/c 12%", "airfoil"), "NACA 2412 t_c 12%");
        assert_eq!(file_stem("", "airfoil"), "airfoil");
        assert_eq!([0, 999, 1000, 12345, 1234567].map(grouped), ["0", "999", "1,000", "12,345", "1,234,567"]);
    }

    /// A number that is nothing at its decimals has no sign, whichever side
    /// of zero it was; any other keeps its sign (review finding 625).
    #[test]
    fn a_rounded_zero_has_no_sign() {
        for v in [0.0, -0.0, 4e-7, -4e-7] {
            assert_eq!([fixed(v, 1), fixed(v, 3), fixed(v, 0)], ["0.0", "0.000", "0"], "{v}");
        }
        assert_eq!([fixed(-0.06, 1), fixed(-4e-7, 7), fixed(2.04, 1), fixed(f64::NEG_INFINITY, 1)], ["-0.1".to_string(), "-0.0000004".into(), "2.0".into(), number(f64::NEG_INFINITY, ".1f")]);
    }

    /// Sections alike give their count once; sections that differ, each
    /// their own, in order.
    #[test]
    fn section_counts_read_per_section_where_they_differ() {
        assert_eq!(section_counts(&[25]), "25");
        assert_eq!(section_counts(&[25, 25]), "25");
        assert_eq!(section_counts(&[13, 12]), "13, 12");
        assert_eq!(section_counts(&[12, 13, 12]), "12, 13, 12");
        assert_eq!(section_counts(&[]), "");
    }
}
