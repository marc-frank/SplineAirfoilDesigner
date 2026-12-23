//! Airfoil coordinate files and spline files.
//!
//! Airfoil files come in Selig order (a name line, then the points from the
//! upper trailing edge over the leading edge to the lower trailing edge) or
//! Lednicer order (point counts, then both surfaces from the leading edge),
//! with many number formats. The reader finds the mistakes files often
//! hold, points far off the outline among them ([`clean_outline`]; the user
//! picks which corrections to take), names the lines with digits that give
//! no point, and keeps the coordinates as the file has them: in its own
//! units, where it puts them.
//! A [`LoadFrame`] can ask for more: turned about the leading edge so the
//! chord is level (Align), and moved and scaled to a unit chord from (0, 0)
//! to (1, 0) (Normalize). The leading edge is the point farthest from the
//! trailing-edge midpoint (the midpoint of the first and last point), as
//! everywhere else ([`Chord`]); a [`Placement`] maps every point of the file
//! to where it loads.

use std::collections::BTreeMap;
use std::path::Path;

use bspline_varpro::curve::cross;
use bspline_varpro::numfmt::{fixed, shortest};
use bspline_varpro::open_uniform_knots;

use crate::formatting::one_line;
use crate::geometry::Chord;
use crate::i18n;
use crate::{bail, Result, Vec2};

/// The text of a data file: UTF-8 (with or without byte order mark),
/// UTF-16 (with a byte order mark, or told by its zero bytes), or else
/// Windows-1252, so no character of a name is lost. Zero bytes in a text
/// that is not UTF-16 (a name padded with them) are left out.
pub fn read_text(path: &Path) -> Result<String> {
    let data = std::fs::read(path).map_err(crate::said::io_error)?;
    Ok(decode(&data))
}

/// Decodes file bytes by the rules of [`read_text`].
pub fn decode(data: &[u8]) -> String {
    use encoding_rs::{UTF_16BE, UTF_16LE, WINDOWS_1252};
    if data.starts_with(&[0xFF, 0xFE]) {
        return UTF_16LE.decode_with_bom_removal(&data[2..]).0.into_owned();
    }
    if data.starts_with(&[0xFE, 0xFF]) {
        return UTF_16BE.decode_with_bom_removal(&data[2..]).0.into_owned();
    }
    // UTF-16 of a data file has the zero bytes of most of its characters on
    // one side of their pairs; zero bytes in a row are on both alike.
    let head = &data[..data.len().min(200)];
    let even = head.iter().step_by(2).filter(|&&b| b == 0).count();
    let odd = head.iter().skip(1).step_by(2).filter(|&&b| b == 0).count();
    if 4 * even.abs_diff(odd) > head.len() {
        let encoding = if even > odd { UTF_16BE } else { UTF_16LE };
        return encoding.decode_without_bom_handling(data).0.into_owned();
    }
    let data: Vec<u8> = data.iter().copied().filter(|&b| b != 0).collect();
    let body = data.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&data);
    match std::str::from_utf8(body) {
        Ok(text) => text.to_string(),
        Err(_) => WINDOWS_1252.decode_without_bom_handling(&data).0.into_owned(),
    }
}

/// Lines as Python's `str.splitlines` splits them.
pub fn split_lines(text: &str) -> Vec<&str> {
    let breaks = |c: char| matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}');
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if breaks(c) {
            lines.push(&text[start..i]);
            let mut end = i + c.len_utf8();
            if c == '\r' && chars.peek().is_some_and(|&(_, n)| n == '\n') {
                chars.next();
                end += 1;
            }
            start = end;
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// A number as written: digits with `_` only between digits are accepted
/// (Python's float syntax); only finite values count.
fn parse_number(text: &str) -> Option<f64> {
    if !text.contains('_') {
        return text.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    }
    let bytes = text.as_bytes();
    let underscores_ok = bytes
        .iter()
        .enumerate()
        .all(|(i, &b)| b != b'_' || (i > 0 && i + 1 < bytes.len() && bytes[i - 1].is_ascii_digit() && bytes[i + 1].is_ascii_digit()));
    if !underscores_ok {
        return None;
    }
    let cleaned: String = text.chars().filter(|&c| c != '_').collect();
    cleaned.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// The fields of a coordinate line as number texts.
///
/// Fields are separated by whitespace, commas or semicolons, or by nothing
/// before a sign (fixed-width columns, `0.95000-0.01200`). A minus sign
/// (U+2212) or an en dash (U+2013), as tables on web pages and in PDFs
/// print the minus, is a minus. In a line without a dot that has two
/// fields or more, a comma before a digit is a decimal comma, between two
/// digits or where it begins a number (`0,5 0,01`, `,5 -,01`); every other
/// comma separates (`1 , 0`, `1, 0`).
/// Fortran `D` exponents become `e`; parentheses and quotes are dropped.
pub fn number_fields(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().map(|c| match c {
        ';' => ' ',
        '\u{2212}' | '\u{2013}' => '-',
        c => c,
    }).collect();
    let numeric = |c: char| c.is_ascii_digit() || c == '.';
    let mut glued: Vec<char> = Vec::with_capacity(chars.len() + 4);
    for (i, &c) in chars.iter().enumerate() {
        if (c == '+' || c == '-') && i > 0 && numeric(chars[i - 1]) && chars.get(i + 1).is_some_and(|&n| numeric(n)) {
            glued.push(' ');
        }
        glued.push(c);
    }
    let decimal_comma = !glued.contains(&'.') && glued.split(|c| c.is_whitespace()).filter(|f| !f.is_empty()).count() >= 2;
    let before_digit = |i: usize| glued.get(i + 1).is_some_and(|c| c.is_ascii_digit());
    let line: String = (0..glued.len())
        .map(|i| match glued[i] {
            ',' if decimal_comma && before_digit(i) => '.',
            ',' => ' ',
            c => c,
        })
        .collect();
    line.split_whitespace().map(|field| fortran_exponent(field.trim_matches(['(', ')', '"', '\'']))).collect()
}

/// `1.0D-03` -> `1.0e-03`.
fn fortran_exponent(field: &str) -> String {
    let chars: Vec<char> = field.chars().collect();
    let mut out = String::with_capacity(field.len());
    for (i, &c) in chars.iter().enumerate() {
        let after_number = i > 0 && (chars[i - 1].is_ascii_digit() || chars[i - 1] == '.');
        let rest = &chars[i + 1..];
        let digit_follows = match rest.first() {
            Some('+' | '-') => rest.get(1).is_some_and(|d| d.is_ascii_digit()),
            Some(d) => d.is_ascii_digit(),
            None => false,
        };
        out.push(if (c == 'd' || c == 'D') && after_number && digit_follows { 'e' } else { c });
    }
    out
}

/// Decimal places of a number as written: `0.0123` has 4, `1.2346e-03`
/// has 7 and `1.23e+01` has 1.
pub fn get_precision(text: &str) -> i32 {
    let lower = text.to_lowercase().replace('d', "e");
    let (mantissa, exponent) = lower.split_once('e').unwrap_or((&lower, ""));
    let decimals = mantissa.split_once('.').map_or(0, |(_, frac)| frac.chars().count() as i32);
    if exponent.is_empty() {
        return decimals;
    }
    exponent.trim().parse::<i32>().map_or(decimals, |e| decimals - e)
}

/// Decimal places of a file's coordinates: the most any number uses,
/// without trailing zeros. A zero at a decimal place that another number
/// fills is a digit of the data; one at a place no number fills is padding.
/// Numbers in e-notation are written to a number of significant digits, so
/// their grid is the coarser the larger they are: the file has at most the
/// fewest decimals any of them writes. Where the plain numbers that use a
/// decimal outnumber them, though, those alone say it: a few in e-notation
/// among them are values too small for the writer's plain notation
/// (`5e-05`), or its noise at zero (`6.123233995736766e-17`), and are no
/// grid of the others.
#[cfg(test)]
fn file_precision(texts: &[&str]) -> i32 {
    precision_of(texts.iter().map(|t| Written::of(t)))
}

/// [`file_precision`] of the numbers written as `written` says.
fn precision_of(written: impl Iterator<Item = Written>) -> i32 {
    let (mut used, mut sci) = (None::<i32>, None::<i32>);
    // The most decimals of the plain numbers, and how many more plain
    // decimals there are than numbers in e-notation.
    let (mut plain, mut more) = (0, 0i64);
    for w in written {
        used = Some(used.map_or(w.used, |u| u.max(w.used)));
        if let Some(p) = w.scientific {
            sci = Some(sci.map_or(p, |s| s.min(p)));
            more -= 1;
        } else if w.used > 0 {
            plain = plain.max(w.used);
            more += 1;
        }
    }
    if more > 0 {
        return plain;
    }
    used.into_iter().chain(sci).min().map_or(0, |p| p.max(0))
}

/// How a number is written, as far as its decimals go. Worked out once,
/// as the number is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Written {
    /// The decimal places it uses: those written, less its trailing zeros,
    /// which a writer pads with (`0.99956000` uses 5, `1.0000` none,
    /// `1.2300e-01` 3).
    used: i32,
    /// In e-notation, the decimal places written ([`get_precision`]).
    scientific: Option<i32>,
}

impl Written {
    fn of(text: &str) -> Self {
        // As `get_precision` reads it, without copies of the text.
        let exponent_at = text.bytes().position(|b| matches!(b, b'e' | b'E' | b'd' | b'D'));
        let (mantissa, exponent) = match exponent_at {
            Some(at) => (&text[..at], &text[at + 1..]),
            None => (text, ""),
        };
        let fraction = mantissa.split_once('.').map(|(_, f)| f);
        let written = fraction.map_or(0, |f| f.chars().count() as i32);
        let used = fraction.map_or(0, |f| f.trim_end_matches('0').chars().count() as i32);
        let power = exponent.trim().parse::<i32>().ok();
        Written {
            used: used - power.unwrap_or(0),
            scientific: exponent_at.map(|_| if exponent.is_empty() { written } else { power.map_or(written, |e| written - e) }),
        }
    }
}

/// A mistake [`clean_outline`] found in a point list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mistake {
    /// The point before written again, `times` more times.
    Repeated { times: usize },
    /// The whole outline written again from here: `points` more points.
    RepeatedOutline { points: usize },
    /// A stray point after the outline came back to the trailing edge.
    AfterTrailingEdge,
    /// A single point far off the line through its neighbours, which the
    /// outline turns out to and back from: mistyped.
    Spike,
    /// A point far off the outline, or a few written one after the other,
    /// with the copies of them: the steps to them are longer than the whole
    /// outline is long without them ([`far_runs`]). A line of prose, a
    /// header or an end-of-data mark read as a point.
    FarOff,
}

/// A mistake and where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub mistake: Mistake,
    /// Index of its (first) point in the list given to [`clean_outline`].
    pub index: usize,
    /// That point as read.
    pub point: Vec2,
    /// Its line in the text, from 1, when read by [`parse_airfoil_text`].
    pub line: Option<usize>,
    /// Indices of the points it removes, in the list given to [`clean_outline`].
    pub removes: Vec<usize>,
}

impl Finding {
    /// Points the mistake removed.
    pub fn removed(&self) -> usize {
        self.removes.len()
    }

    /// The mistake in words, for a report.
    pub fn description(&self) -> String {
        match self.mistake {
            Mistake::Repeated { times } => i18n::tf("core-mistake-repeated", &[("count", crate::formatting::whole((times + 1) as u64))]),
            Mistake::RepeatedOutline { points } => {
                i18n::tf("core-mistake-repeated-outline", &[("points", crate::formatting::whole(points as u64))])
            }
            Mistake::AfterTrailingEdge => i18n::t("core-mistake-after-trailing-edge"),
            Mistake::Spike => i18n::t("core-mistake-spike"),
            Mistake::FarOff => i18n::t("core-mistake-far-off"),
        }
    }
}

/// What [`clean_outline`] removed from a point list, in the list's order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cleanup {
    pub findings: Vec<Finding>,
}

impl Cleanup {
    /// Whether anything was removed.
    pub fn any(&self) -> bool {
        !self.findings.is_empty()
    }

    /// Points removed in all.
    pub fn removed(&self) -> usize {
        self.findings.iter().map(Finding::removed).sum()
    }

    /// Points removed by the mistakes `kind` picks.
    pub fn removed_by(&self, kind: impl Fn(&Mistake) -> bool) -> usize {
        self.findings.iter().filter(|f| kind(&f.mistake)).map(Finding::removed).sum()
    }
}

/// At most this many points after the last trailing-edge point are taken
/// for strays (after repeated points are merged); more are an outline part.
const MAX_STRAY_TAIL: usize = 2;

/// A spike stands off the line through its neighbours by more than this
/// fraction of the outline's size.
const SPIKE_OFFSET: f64 = 1e-3;

/// A turn of the outline from one step to the next sharper than this is a
/// corner: 60 degrees.
const SHARP: f64 = std::f64::consts::FRAC_PI_3;

/// A run of points at the ends of an outline that goes round its nose is far
/// off beyond this many lengths of the outline from the corner it closes to.
/// The corner is only estimated: the rear of a coarse outline with a hollow
/// side can lie more than one length past it.
const PAST_CORNER: f64 = 3.0;

/// A run of points at an end of an open line is far off beyond this many
/// lengths of the line. An open line has no corner to measure from, and a
/// trailing edge one step behind the nose, as of a flat lower side, can lie
/// many lengths of the points about the nose from them.
const OFF_OPEN_LINE: f64 = 20.0;

/// The turn between two steps of an outline, signed; none where one of
/// them has no length (the points beside a point written between two
/// copies of another).
fn turn(u: Vec2, v: Vec2) -> f64 {
    if u.norm() > 0.0 && v.norm() > 0.0 {
        cross(u, v).atan2(u.dot(&v))
    } else {
        0.0
    }
}

/// The points of `coords` far off the outline, as runs of indices in
/// order, each point with the copies of it written right after it: copies
/// one after the other are one place. The runs far off ([`far_runs`]) are
/// taken out and the places left are judged again, while five places or
/// more are left. A run at both ends of the list is two runs here, one at
/// each end.
fn far_off(coords: &[Vec2]) -> Vec<Vec<usize>> {
    let mut places: Vec<Vec<usize>> = Vec::new();
    for (i, q) in coords.iter().enumerate() {
        match places.last_mut() {
            Some(place) if coords[place[0]] == *q => place.push(i),
            _ => places.push(vec![i]),
        }
    }
    let mut far = Vec::new();
    while places.len() >= 5 {
        let m = places.len();
        let at: Vec<Vec2> = places.iter().map(|place| coords[place[0]]).collect();
        let runs = far_runs(&at);
        if runs.is_empty() {
            break;
        }
        let mut gone = vec![false; m];
        for (first, last) in runs {
            let parts = if first <= last { vec![(first, last)] } else { vec![(0, last), (first, m - 1)] };
            for (from, to) in parts {
                (from..=to).for_each(|k| gone[k] = true);
                far.push((from..=to).flat_map(|k| places[k].iter().copied()).collect());
            }
        }
        places = places.into_iter().zip(gone).filter(|(_, gone)| !gone).map(|(place, _)| place).collect();
    }
    far.sort();
    far
}

/// The runs of places far off the outline through `at` (one point a place, in
/// order), found together, as `(first, last)`: a place or a few in a row
/// where the list is taken as a ring, so that `first > last` is a run at both
/// ends of the list (`first..` and `..=last`). None where there are none.
///
/// A run's reach is the shorter of the two steps of the ring that join it to
/// the rest. Only a run shorter than its reach is judged: far points written
/// together are, while a stretch that holds an outline between two far points
/// holds the long steps from them into it. The outline without some runs is
/// the other places in order, joined straight across the runs, and its length
/// that of its steps, which hardly depends on how closely its points follow
/// each other: they crowd at the nose, and the rear of a coarse outline may
/// be a few long steps. A run is far off when, with all the runs found taken
/// out:
/// - between two places, its reach is longer than the outline and the outline
///   turns by less than [`SHARP`] at the places beside it: a place that
///   closes the shape, the nose of a coarse wedge, stays;
/// - at the ends of an outline that, seen from the run, goes away and comes
///   back, as round a nose, it lies more than [`PAST_CORNER`] times as far
///   from the [`corner`] the outline closes to as the whole outline, with the
///   steps from where it closes to the corner, is long. Walked from the run,
///   the outline has come back once a place lies nearer to its first one than
///   to the place farthest from that before, and it closes at the place from
///   there on that comes nearest to its first one, else at its other end:
///   both sides listed from the nose close at the nose, and a stray point
///   after the outline does not hide where it closes. An outline without such
///   a corner keeps its ends;
/// - at an end of any other outline, an open line, its reach is longer than
///   [`OFF_OPEN_LINE`] times the line, which turns by [`SHARP`] or more
///   where the run joins it.
///
/// Runs that neither share a place nor follow each other in the list are
/// taken, the longest reach for each of their places first, while they hold a
/// fifth of the places at most: more than that are part of the outline, as
/// the nose of a coarse one whose other points crowd at its trailing edge.
/// The fewest of the first of them that are all far off without one another
/// are returned: far points that keep the outline long for one another are
/// found together.
fn far_runs(at: &[Vec2]) -> Vec<(usize, usize)> {
    let m = at.len();
    let distance = |a: usize, b: usize| (at[a] - at[b]).norm();
    let steps: Vec<f64> = (0..m).map(|k| distance(k, (k + 1) % m)).collect();
    // How many places a run has, and which.
    let count = |first: usize, last: usize| (last + m - first) % m + 1;
    let members = |first: usize, last: usize| (first..first + count(first, last)).map(move |k| k % m);
    let mut runs: Vec<(usize, usize, f64)> = Vec::new();
    for first in 0..m {
        let into = steps[(first + m - 1) % m];
        let mut length = 0.0;
        for last in (first..first + m / 5).map(|k| k % m) {
            let reach = into.min(steps[last]);
            if length < reach {
                runs.push((first, last, reach));
            }
            length += steps[last];
            if length >= into {
                break;
            }
        }
    }
    let per_place = |&(first, last, reach): &(usize, usize, f64)| reach / count(first, last) as f64;
    runs.sort_by(|a, b| per_place(b).total_cmp(&per_place(a)));
    let mut taken = vec![false; m];
    let mut left = m / 5;
    runs.retain(|&(first, last, _)| {
        let touches = members(first, last).any(|k| taken[k]) || first > 0 && taken[first - 1] || last + 1 < m && taken[last + 1];
        if touches || count(first, last) > left {
            return false;
        }
        members(first, last).for_each(|k| taken[k] = true);
        left -= count(first, last);
        true
    });

    let outline = |gone: &[bool]| -> Vec<Vec2> { (0..m).filter(|&k| !gone[k]).map(|k| at[k]).collect() };
    let long = |o: &[Vec2]| o.windows(2).map(|w| (w[1] - w[0]).norm()).sum::<f64>();
    let turns = |a: Vec2, b: Vec2, c: Vec2| turn(b - a, c - b).abs();
    let far = |&(first, last, reach): &(usize, usize, f64), gone: &[bool], o: &[Vec2], length: f64| {
        // The places of the outline before the run.
        let j = if first <= last { (0..first).filter(|&k| !gone[k]).count() } else { 0 };
        if j > 0 && j < o.len() {
            let (before, after) = (o[j - 1], o[j]);
            return reach > length && (j < 2 || turns(o[j - 2], before, after) < SHARP) && o.get(j + 1).is_none_or(|&q| turns(before, after, q) < SHARP);
        }
        // The outline from the end where the run hangs.
        let (hangs, line) = if j == 0 { (at[last], o.to_vec()) } else { (at[first], o.iter().rev().copied().collect()) };
        if away_and_back(hangs, &line) {
            let from = |k: usize| (line[k] - line[0]).norm();
            let mut farthest = 0;
            let back = (1..line.len()).find(|&k| {
                let back = from(k) < (line[k] - line[farthest]).norm();
                if from(k) > from(farthest) {
                    farthest = k;
                }
                back
            });
            let closes = back.and_then(|b| (b..line.len()).min_by(|&a, &b| from(a).total_cmp(&from(b)))).unwrap_or(line.len() - 1);
            corner(&line[..=closes]).is_some_and(|c| {
                let closed = length + (line[0] - c).norm() + (line[closes] - c).norm();
                members(first, last).all(|k| (at[k] - c).norm() > PAST_CORNER * closed)
            })
        } else {
            reach > OFF_OPEN_LINE * length && turns(hangs, line[0], line[1]) >= SHARP
        }
    };
    // The outline is never shorter than without all the runs taken, so a
    // run whose reach is no longer than that is no far one.
    let least = long(&outline(&taken));
    let mut gone = vec![false; m];
    for (i, &(first, last, _)) in runs.iter().enumerate().take_while(|(_, run)| run.2 > least) {
        members(first, last).for_each(|k| gone[k] = true);
        let o = outline(&gone);
        let length = long(&o);
        if runs[..=i].iter().all(|run| far(run, &gone, &o, length)) {
            return runs[..=i].iter().map(|&(first, last, _)| (first, last)).collect();
        }
    }
    Vec::new()
}

/// The corner the outline through `line` closes to: the point where its ends
/// meet, else where the edges of its hull that end at its two ends, continued
/// past them, meet. None where they do not meet, as at the points about a
/// nose, whose sides still part.
///
/// The hull's edge at an end is the line to it from the place that, seen
/// from there, lies farthest round from the other end on the outline's side:
/// the last step where the outline is convex there. At a blunt trailing edge
/// whose end points were moved apart, so that its last steps part, the edges
/// pass the sides further in and still meet.
fn corner(line: &[Vec2]) -> Option<Vec2> {
    let (e, s) = (*line.first()?, *line.last()?);
    let gap = s - e;
    if gap == Vec2::zeros() {
        return Some(e);
    }
    // The outline's side of the gap: that of the place deepest behind it.
    let depth = |q: Vec2| cross(gap, q - e);
    let side = line.iter().map(|&q| depth(q)).fold(0.0, |f: f64, d| if d.abs() > f.abs() { d } else { f }).signum();
    // The hull's edge that ends at `end`, from inside the outline, where
    // `towards` leads to the other end.
    let edge = |end: Vec2, towards: Vec2, side: f64| {
        let round = |q: &Vec2| (side * cross(towards, q - end)).atan2(towards.dot(&(q - end)));
        line.iter().filter(|&&q| q != e && q != s).max_by(|a, b| round(a).total_cmp(&round(b))).map(|q| end - q)
    };
    let (u, w) = (edge(e, gap, side)?, edge(s, -gap, -side)?);
    // Where `e + a u = s + b w`, with a and b not negative.
    let d = cross(u, w);
    let (a, b) = (cross(gap, w) / d, cross(gap, u) / d);
    (a >= 0.0 && b >= 0.0 && a.is_finite()).then(|| e + a * u)
}

/// Whether a line both goes away from `to` and comes nearer to it, from one
/// of its points to the next, as an outline that goes round its nose does
/// seen from its trailing edge.
fn away_and_back(to: Vec2, line: &[Vec2]) -> bool {
    let (mut away, mut back, mut before) = (false, false, None::<f64>);
    for &q in line {
        let d = (q - to).norm();
        if let Some(b) = before {
            away |= d > b;
            back |= d < b;
        }
        before = Some(d);
    }
    away && back
}

/// How many of the last `items` are its first ones again, the most there
/// are (fewer than all): in one pass, by the prefix function of Knuth,
/// Morris and Pratt.
fn repeated_start<T: Copy>(items: &[T], same: impl Fn(T, T) -> bool) -> usize {
    // Of the items up to each one, how many at their end are the first again.
    let mut again = vec![0; items.len()];
    for i in 1..items.len() {
        let mut k: usize = again[i - 1];
        while k > 0 && !same(items[i], items[k]) {
            k = again[k - 1];
        }
        again[i] = k + usize::from(same(items[i], items[k]));
    }
    again.last().copied().unwrap_or(0)
}

/// Points without the mistakes airfoil files often hold, each of which makes
/// a fitted curve loop: a point far off the outline (a line of prose or an
/// end-of-data mark read as a point), a point written twice in a row (the
/// fit has to stop and turn back to pass it twice), the outline written
/// twice, stray points after the closing trailing-edge point (`0 0` lines,
/// padding rows), and a single mistyped point that sticks out of the
/// outline, to either side. The points far off are found first; the other
/// mistakes are judged by the outline without them, so that a far point
/// does not make the outline seem as large as the distance to it.
pub fn clean_outline(coords: Vec<Vec2>) -> (Vec<Vec2>, Cleanup) {
    let mut report = Cleanup::default();
    if coords.len() < 4 {
        return (coords, report);
    }
    let found = |report: &mut Cleanup, mistake: Mistake, removes: Vec<usize>| {
        let index = removes[0];
        report.findings.push(Finding { mistake, index, point: coords[index], line: None, removes });
    };
    let mut far = vec![false; coords.len()];
    for run in far_off(&coords) {
        run.iter().for_each(|&i| far[i] = true);
        found(&mut report, Mistake::FarOff, run);
    }
    // The points kept, as indices into `coords`.
    let mut keep: Vec<usize> = (0..coords.len()).filter(|&i| !far[i]).collect();
    let (lo, hi) = keep.iter().fold((Vec2::repeat(f64::INFINITY), Vec2::repeat(f64::NEG_INFINITY)), |(l, h), &i| (l.inf(&coords[i]), h.sup(&coords[i])));
    let size = (hi - lo).max();
    if !(size > 0.0) {
        return (keep.iter().map(|&i| coords[i]).collect(), report);
    }
    let same = |a: usize, b: usize| (coords[a] - coords[b]).norm() <= 1e-9 * size;
    // Repeats merge into the first.
    let dedup = |keep: &mut Vec<usize>, report: &mut Cleanup| {
        let mut kept: Vec<usize> = Vec::with_capacity(keep.len());
        let mut run: Vec<usize> = Vec::new();
        for &i in keep.iter() {
            if kept.last().is_some_and(|&last| same(last, i)) {
                run.push(i);
                continue;
            }
            if !run.is_empty() {
                found(report, Mistake::Repeated { times: run.len() }, std::mem::take(&mut run));
            }
            kept.push(i);
        }
        if !run.is_empty() {
            found(report, Mistake::Repeated { times: run.len() }, run);
        }
        *keep = kept;
    };
    dedup(&mut keep, &mut report);

    // The outline twice or more: the points from the first return to the start on repeat the start.
    let n = keep.len();
    let p = n - repeated_start(&keep, same);
    if p + 3 <= n {
        // Where the copies share the point they meet at (a closed outline,
        // its seam merged above) the first one ends with it. An outline
        // whose ends differ is whole before it: the point there is the
        // second copy's first, and would close the open trailing edge. So
        // copies of an open outline have a multiple of its points, copies
        // of a closed one a point more.
        let first = if n % p == 0 { p } else { p + 1 };
        found(&mut report, Mistake::RepeatedOutline { points: n - first }, keep[first..].to_vec());
        keep.truncate(first);
    }

    // Strays after the trailing edge: the last surface ends at its largest x,
    // or comes back from there towards the first point (closing a blunt
    // edge); a stray `0 0` is no leading edge, so the last points are not
    // searched for it.
    let pts: Vec<Vec2> = keep.iter().map(|&i| coords[i]).collect();
    let n = pts.len();
    let le = (0..n.saturating_sub(MAX_STRAY_TAIL).max(1)).fold(0, |b, i| if pts[i].x < pts[b].x { i } else { b });
    let te = (le..n).fold(le, |b, i| if pts[i].x >= pts[b].x { i } else { b });
    let tail = n - 1 - te;
    let te_gap = (pts[te] - pts[0]).norm();
    if n > MAX_STRAY_TAIL + 2 && tail > 0 && tail <= MAX_STRAY_TAIL && te > le && pts[te + 1..].iter().all(|p| (p - pts[0]).norm() > te_gap) {
        for &i in &keep[te + 1..] {
            found(&mut report, Mistake::AfterTrailingEdge, vec![i]);
        }
        keep.truncate(te + 1);
    }

    // Spikes: a mistyped point is one the outline leaves the line for and
    // comes back from, to whichever side. The outline turns out to it at
    // the point before, sharply round it, and back into line at the point
    // after: the turn at it goes against the turns at both points beside
    // it. Or it leaves and comes back to the same place. A corner of the
    // shape (a sharp nose, the corner of a blunt trailing edge) turns the
    // outline one way only; the side the outline turns to all round (the
    // sign of its area) does not tell them apart, since a mistyped point
    // can stick out as well as in.
    let pts: Vec<Vec2> = keep.iter().map(|&i| coords[i]).collect();
    let is_spike = |i: usize| {
        let (before, a, p, b, after) = (pts[i - 2], pts[i - 1], pts[i], pts[i + 1], pts[i + 2]);
        let (ab, ap, pb) = (b - a, p - a, b - p);
        let base = ab.norm();
        let offset = if base > 0.0 { cross(ab, ap).abs() / base } else { ap.norm() };
        if offset <= SPIKE_OFFSET * size {
            return false;
        }
        let out_and_back = ap.norm().min(pb.norm()) > 10.0 * base;
        let at = turn(ap, pb);
        let turns_back = at.abs() > SHARP && turn(a - before, ap) * at < 0.0 && turn(pb, after - b) * at < 0.0;
        out_and_back || turns_back
    };
    // A mistyped point is one the outline does without: taken out, the
    // outline runs on smoothly through the points beside it. A point of
    // the shape is one it does not do without: taken out, the points
    // beside it are left as corners (the sharp nose of a thin wedge, whose
    // sides would be joined by a blunt front, or a sharp nose whose sides
    // bend in a little just behind it, so the points beside it turn
    // slightly the other way).
    let smooth_without = |i: usize| {
        let (before, a, b, after) = (pts[i - 2], pts[i - 1], pts[i + 1], pts[i + 2]);
        turn(a - before, b - a).abs() < SHARP && turn(b - a, after - b).abs() < SHARP
    };
    // The points next to the ends shape a blunt trailing edge and are kept.
    let spikes: Vec<usize> = (2..pts.len().saturating_sub(2)).filter(|&i| is_spike(i) && smooth_without(i)).collect();
    // Only lone ones: two spikes side by side are a feature of the shape.
    let lone: Vec<usize> = spikes.chunk_by(|a, b| a + 1 == *b).filter(|side_by_side| side_by_side.len() == 1).map(|one| one[0]).collect();
    if !lone.is_empty() {
        for &k in &lone {
            found(&mut report, Mistake::Spike, vec![keep[k]]);
        }
        keep = keep.iter().enumerate().filter(|(k, _)| lone.binary_search(k).is_err()).map(|(_, &i)| i).collect();
        dedup(&mut keep, &mut report);
    }
    report.findings.sort_by_key(|f| f.index);
    (keep.iter().map(|&i| coords[i]).collect(), report)
}

/// Where an airfoil that is read is put. Both false (the default): where
/// the file has it, in its units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LoadFrame {
    /// Moved and scaled to a unit chord: the leading edge (the point
    /// farthest from the trailing-edge midpoint) exactly to (0, 0), the
    /// chord exactly 1 long, whatever the data (to the rounding of f64).
    /// Data most of whose values exceed 2 are taken to be in percent of the
    /// chord and divided by 100 first.
    pub normalize: bool,
    /// Turned about the leading edge until the trailing-edge midpoint is
    /// exactly level with it, in the file's units. With Normalize too, the
    /// chord then runs exactly from (0, 0) to (1, 0).
    pub align: bool,
}

impl LoadFrame {
    /// Both steps, the chord exactly from (0, 0) to (1, 0), or neither.
    pub fn aligned(on: bool) -> Self {
        LoadFrame { normalize: on, align: on }
    }
}

/// Where the points of an outline go when it loads in a [`LoadFrame`]: a
/// map of the plane that divides, turns about the leading edge, and moves
/// and scales, the same for every point. Computed from the points that are
/// kept, it maps every point of the file, so that what loads can be shown
/// beside the points it was read from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Lengths are divided by this first: 100 for data in percent of the
    /// chord (Normalize), else 1.
    pub divisor: f64,
    /// The leading edge, after that division: the point the outline is
    /// turned about, and (normalized) moved to (0, 0).
    pub leading: Vec2,
    /// The direction of the chord before the turn, which the turn brings
    /// onto x (Align): a unit vector, (1, 0) where the outline is not
    /// turned.
    pub direction: Vec2,
    /// The chord lengths are divided by last, with the leading edge moved
    /// to (0, 0) (Normalize); `None` where the outline is not moved.
    pub chord: Option<f64>,
}

impl Placement {
    /// Every point where it is.
    pub const IDENTITY: Placement = Placement { divisor: 1.0, leading: Vec2::new(0.0, 0.0), direction: Vec2::new(1.0, 0.0), chord: None };

    /// Where `points` (an outline in Selig order) go in `frame`. A frame
    /// without either step, or points too few or too degenerate to have a
    /// chord, leave every point where it is (Normalize still divides data
    /// in percent by 100).
    pub fn of(points: &[Vec2], frame: LoadFrame) -> Placement {
        let mut placement = Placement::IDENTITY;
        if points.len() < 3 || !(frame.normalize || frame.align) {
            return placement;
        }
        if frame.normalize && points.iter().filter(|p| p.x.abs() > 2.0 || p.y.abs() > 2.0).count() as f64 > points.len() as f64 / 2.0 {
            placement.divisor = 100.0;
        }
        let divided: Vec<Vec2> = points.iter().map(|&p| placement.divided(p)).collect();
        let Some(chord) = Chord::of(&divided) else { return placement };
        placement.leading = chord.leading;
        if frame.align {
            placement.direction = chord.direction();
        }
        if frame.normalize {
            placement.chord = Some(chord.length());
        }
        placement
    }

    /// Where `point` goes.
    pub fn apply(&self, point: Vec2) -> Vec2 {
        self.placed(self.divided(point))
    }

    /// The factor every length is multiplied by.
    pub fn scale(&self) -> f64 {
        let divided = 1.0 / self.divisor;
        self.chord.map_or(divided, |c| divided / c)
    }

    /// Whether every point stays where it is.
    pub fn is_identity(&self) -> bool {
        self.divisor == 1.0 && self.direction == Vec2::new(1.0, 0.0) && self.chord.is_none()
    }

    fn divided(&self, point: Vec2) -> Vec2 {
        if self.divisor == 1.0 {
            point
        } else {
            point / self.divisor
        }
    }

    /// A point after the division, turned and moved and scaled.
    fn placed(&self, point: Vec2) -> Vec2 {
        let turned = self.direction != Vec2::new(1.0, 0.0);
        if !turned && self.chord.is_none() {
            return point;
        }
        let d = point - self.leading;
        let e = self.direction;
        let d = if turned { Vec2::new(d.x * e.x + d.y * e.y, cross(e, d)) } else { d };
        match self.chord {
            Some(c) => d / c,
            None => self.leading + d,
        }
    }
}

/// Decimal places of data written with `precision` decimals once its
/// lengths are multiplied by `scale`, rounded down unless within a few
/// percent of a whole number.
pub fn scaled_precision(precision: i32, scale: f64) -> i32 {
    if !scale.is_finite() || scale <= 0.0 {
        return precision;
    }
    let value = precision as f64 - scale.log10();
    let nearest = value.round_ties_even();
    let result = if (value - nearest).abs() < 0.05 { nearest } else { value.floor() };
    (result as i32).max(0)
}

/// A coordinate line read as numbers, with how they are written.
struct Row {
    point: Vec2,
    written: [Written; 2],
    /// Line in the text, from 1.
    line: usize,
}

/// Whether a pair is a Lednicer header: two whole point counts.
fn is_point_counts(p: Vec2) -> bool {
    p.x >= 2.0 && p.y >= 2.0 && p.x == p.x.trunc() && p.y == p.y.trunc()
}

/// The points of `rows` without those far off the outline ([`far_off`]): a
/// first row is judged by the box of these, which an end-of-data mark after
/// the outline does not widen.
fn near_points(rows: &[Row]) -> Vec<Vec2> {
    let points: Vec<Vec2> = rows.iter().map(|r| r.point).collect();
    let far = far_off(&points).concat();
    (0..points.len()).filter(|i| !far.contains(i)).map(|i| points[i]).collect()
}

/// Point counts that roughly match the rows after them, which start at the
/// leading edge (a Selig file starts at the trailing edge).
fn is_lednicer(rows: &[Row]) -> bool {
    if rows.len() <= 4 || !is_point_counts(rows[0].point) {
        return false;
    }
    let n = rows.len() - 1;
    if (rows[0].point.x + rows[0].point.y - n as f64).abs() > (n / 10).max(2) as f64 {
        return false;
    }
    let (lo, hi) = near_points(&rows[1..]).iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), q| (l.min(q.x), h.max(q.x)));
    let first = rows[1].point.x;
    first - lo < hi - first
}

/// A first row far outside the box of the others: a name that reads as
/// numbers (`0012 64`), not a point.
fn is_stray_first_row(rows: &[Row]) -> bool {
    if rows.len() <= 4 {
        return false;
    }
    let rest = near_points(&rows[1..]);
    let lo = rest.iter().fold(Vec2::repeat(f64::INFINITY), |m, p| m.inf(p));
    let hi = rest.iter().fold(Vec2::repeat(f64::NEG_INFINITY), |m, p| m.sup(p));
    let margin = 0.5 * (hi.x - lo.x).max(hi.y - lo.y);
    let p = rows[0].point;
    !(lo.x - margin <= p.x && p.x <= hi.x + margin && lo.y - margin <= p.y && p.y <= hi.y + margin)
}

/// Lednicer surfaces (upper then lower, both from the leading edge) in
/// Selig order; the leading-edge point once. The lower surface begins
/// where the header's counts say, if they add up to the points and x steps
/// back there, as it does from the trailing edge to the nose; else at the
/// longest step back.
fn lednicer_to_selig(coords: &[Vec2], n_upper: usize, n_lower: usize) -> Vec<usize> {
    let mut n_upper = n_upper;
    if n_upper + n_lower != coords.len() || coords[n_upper].x >= coords[n_upper - 1].x {
        let steps: Vec<f64> = coords.windows(2).map(|w| w[1].x - w[0].x).collect();
        n_upper = (0..steps.len()).fold(0, |b, i| if steps[i] < steps[b] { i } else { b }) + 1;
    }
    let n_upper = n_upper.min(coords.len());
    let mut lower_start = n_upper;
    if n_upper > 0 && n_upper < coords.len() && coords[n_upper] == coords[0] {
        lower_start += 1;
    }
    (0..n_upper).rev().chain(lower_start..coords.len()).collect()
}

/// Whether a line, after any backslashes, reads as something else than a
/// name: as a comment (`#2`), or as a point (`63-415`, `0012 64`).
fn no_plain_name(line: &str) -> bool {
    let line = line.trim_start_matches('\\');
    let content = line.split('#').next().unwrap();
    line.starts_with('#') || coordinate_pair(content.trim()).is_some()
}

/// A name line of an airfoil or spline file: one that reads as a comment
/// or a point (after any backslashes) gets one backslash more, with which
/// it is a name.
pub fn name_line(name: &str) -> String {
    let name = name.trim();
    if no_plain_name(name) {
        format!("\\{name}")
    } else {
        name.to_string()
    }
}

/// The name a header line holds: undoes [`name_line`].
pub fn name_of_line(line: &str) -> String {
    if line.starts_with('\\') && no_plain_name(line) {
        line[1..].to_string()
    } else {
        line.to_string()
    }
}

/// An airfoil read from text.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedAirfoil {
    /// The name the text holds, or the file name.
    pub name: Option<String>,
    /// The coordinates in Selig order without the file's mistakes (every
    /// correction), where the file has them (the default [`LoadFrame`]).
    pub coords: Vec<Vec2>,
    /// Decimal places of `coords`: those the values kept use.
    pub precision: i32,
    /// Mistakes in the file that were removed, with their lines.
    pub cleanup: Cleanup,
    /// The points as the file has them (in Selig order, every point read);
    /// the findings' indices point into it.
    pub read_points: Vec<Vec2>,
    /// How the x and y of each of `read_points` are written.
    read_written: Vec<[Written; 2]>,
    /// Decimal places the file's values use.
    read_precision: i32,
    /// The lines after the first point that hold a digit but give no
    /// point (from 1), in order: left out, whatever they hold (a damaged
    /// coordinate line, prose with a date after the points).
    pub skipped_lines: Vec<usize>,
}

impl ParsedAirfoil {
    /// The coordinates and their decimal places with only the corrections
    /// `accept` picks (one entry per finding; all true gives `coords`, all
    /// false the points as read), placed in `frame`
    /// ([`Self::placement`]). The decimals are those of the points kept (a
    /// mistyped point that is removed is no digit of the data), scaled with
    /// them where they are normalized; turning leaves them as they are.
    pub fn with_corrections(&self, accept: &[bool], frame: LoadFrame) -> (Vec<Vec2>, i32) {
        let (points, _, decimals) = self.placed(accept, frame);
        (points, decimals)
    }

    /// [`Self::with_corrections`] with the placement that places them, in
    /// one go: the points that load, where they go, their decimals.
    pub fn placed(&self, accept: &[bool], frame: LoadFrame) -> (Vec<Vec2>, Placement, i32) {
        let removed = self.removed(accept);
        let points = self.kept_points(&removed);
        let placement = Placement::of(&points, frame);
        let decimals = scaled_precision(self.kept_precision(&removed), placement.scale());
        (points.iter().map(|&p| placement.apply(p)).collect(), placement, decimals)
    }

    /// Every correction taken, in `frame`.
    pub fn corrected(&self, frame: LoadFrame) -> (Vec<Vec2>, i32) {
        self.with_corrections(&vec![true; self.cleanup.findings.len()], frame)
    }

    /// The points as read, every one, in `frame`.
    pub fn as_read(&self, frame: LoadFrame) -> (Vec<Vec2>, i32) {
        self.with_corrections(&[], frame)
    }

    /// Where the points go with the corrections `accept` picks in `frame`:
    /// computed from the points [`Self::with_corrections`] keeps, it maps
    /// every one of `read_points`, those removed too, to where it loads.
    pub fn placement(&self, accept: &[bool], frame: LoadFrame) -> Placement {
        Placement::of(&self.kept_points(&self.removed(accept)), frame)
    }

    /// The decimal places the file's values use (of all `read_points`).
    pub fn read_precision(&self) -> i32 {
        self.read_precision
    }

    /// The points the corrections `accept` picks remove.
    fn removed(&self, accept: &[bool]) -> std::collections::HashSet<usize> {
        self.cleanup.findings.iter().zip(accept).filter(|(_, &a)| a).flat_map(|(f, _)| f.removes.iter().copied()).collect()
    }

    /// The points kept where `removed` are removed.
    fn kept_points(&self, removed: &std::collections::HashSet<usize>) -> Vec<Vec2> {
        (0..self.read_points.len()).filter(|i| !removed.contains(i)).map(|i| self.read_points[i]).collect()
    }

    /// The decimals of the values kept where `removed` are removed, as
    /// written.
    fn kept_precision(&self, removed: &std::collections::HashSet<usize>) -> i32 {
        precision_of((0..self.read_written.len()).filter(|i| !removed.contains(i)).flat_map(|i| self.read_written[i]))
    }
}

/// Reads an airfoil file; `None` when it holds no coordinates.
pub fn parse_airfoil_file(path: &Path) -> Result<Option<ParsedAirfoil>> {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned());
    Ok(parse_airfoil_text(&read_text(path)?, stem.as_deref()))
}

/// The point a coordinate line gives, its first two fields
/// ([`number_fields`]) where both are numbers, with how they are written.
/// A line of plain numbers between spaces, as most files are, is split
/// where it stands, without copying it.
fn coordinate_pair(content: &str) -> Option<(Vec2, [Written; 2])> {
    let pair = |x: &str, y: &str| Some((Vec2::new(parse_number(x)?, parse_number(y)?), [Written::of(x), Written::of(y)]));
    if is_plain(content) {
        let mut fields = content.split_whitespace();
        return pair(fields.next()?, fields.next()?);
    }
    let fields = number_fields(content);
    pair(fields.first()?, fields.get(1)?)
}

/// Whether [`number_fields`] would only split `line` at its spaces: it
/// holds digits, points, signs, `e` and spaces only, and no sign between
/// two numbers without a space (`0.95000-0.01200`).
fn is_plain(line: &str) -> bool {
    let bytes = line.as_bytes();
    let numeric = |b: u8| b.is_ascii_digit() || b == b'.';
    bytes.iter().enumerate().all(|(i, &b)| match b {
        b'0'..=b'9' | b'.' | b'e' | b'E' | b' ' | b'\t' => true,
        b'+' | b'-' => !(i > 0 && numeric(bytes[i - 1]) && bytes.get(i + 1).is_some_and(|&n| numeric(n))),
        _ => false,
    })
}

/// Reads airfoil coordinates from text (for example copied from a web
/// page); `file_name` is the name when the text has none.
pub fn parse_airfoil_text(text: &str, file_name: Option<&str>) -> Option<ParsedAirfoil> {
    let lines: Vec<(&str, &str, usize)> = split_lines(text.trim_start_matches('\u{feff}'))
        .into_iter()
        .enumerate()
        .filter_map(|(number, line)| {
            // The whole line is kept for a name, which may hold a # ("NACA 0012 #2").
            let content = line.split('#').next().unwrap().trim();
            (!content.is_empty()).then(|| (content, line.trim(), number + 1))
        })
        .collect();
    let first_line = lines.first()?.1;
    let mut name = file_name.map(str::to_string);
    let mut rows: Vec<Row> = Vec::new();
    let mut first_is_row = false;
    let mut skipped_lines = Vec::new();
    for (i, (content, _, line)) in lines.iter().enumerate() {
        match coordinate_pair(content) {
            Some((point, written)) => {
                rows.push(Row { point, written, line: *line });
                first_is_row |= i == 0;
            }
            None if i == 0 => name = Some(name_of_line(first_line)),
            None if !rows.is_empty() && content.chars().any(|c| c.is_ascii_digit()) => skipped_lines.push(*line),
            None => {}
        }
    }
    if first_is_row && !is_lednicer(&rows) && (is_lednicer(&rows[1..]) || is_stray_first_row(&rows)) {
        name = Some(first_line.to_string());
        rows.remove(0);
    }
    let order: Vec<usize> = if is_lednicer(&rows) {
        let header = rows.remove(0).point;
        let points: Vec<Vec2> = rows.iter().map(|r| r.point).collect();
        lednicer_to_selig(&points, header.x as usize, header.y as usize)
    } else {
        (0..rows.len()).collect()
    };
    if order.is_empty() {
        return None;
    }
    // The first row may have been a name or a Lednicer header: the lines
    // named are those after the first point.
    skipped_lines.retain(|&line| line > rows[0].line);
    let coords: Vec<Vec2> = order.iter().map(|&i| rows[i].point).collect();
    let read_written: Vec<[Written; 2]> = order.iter().map(|&i| rows[i].written).collect();
    let read_precision = precision_of(read_written.iter().flatten().copied());
    let (_, mut cleanup) = clean_outline(coords.clone());
    for f in &mut cleanup.findings {
        f.line = Some(rows[order[f.index]].line);
    }
    let name = name.map(|n| one_line(&n));
    let mut parsed = ParsedAirfoil { name, coords: vec![], precision: 0, cleanup, read_points: coords, read_written, read_precision, skipped_lines };
    // Every correction: the points the cleanup keeps, with their decimals,
    // where the file has them.
    (parsed.coords, parsed.precision) = parsed.corrected(LoadFrame::default());
    Some(parsed)
}

/// Number of decimals written: 8 by default, at most 16.
fn decimals(precision: Option<i32>) -> usize {
    precision.unwrap_or(8).clamp(0, 16) as usize
}

fn point_line(p: Vec2, d: usize) -> String {
    format!("{} {}\n", fixed(p.x, d), fixed(p.y, d))
}

fn write_file(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(crate::said::io_error)?;
    }
    std::fs::write(path, text).map_err(crate::said::io_error)
}

/// Writes coordinates in Selig format with an optional name line.
pub fn export_airfoil_data(path: &Path, coords: &[Vec2], name: Option<&str>, precision: Option<i32>) -> Result<()> {
    write_file(path, &airfoil_data_text(coords, name, precision)?)
}

/// The text [`export_airfoil_data`] writes.
pub fn airfoil_data_text(coords: &[Vec2], name: Option<&str>, precision: Option<i32>) -> Result<String> {
    if coords.is_empty() {
        bail!("{}", i18n::t("core-export-no-coordinates"));
    }
    let d = decimals(precision);
    let mut text = String::new();
    if let Some(name) = name.filter(|n| !n.is_empty()) {
        text += &name_line(name);
        text.push('\n');
    }
    for &p in coords {
        text += &point_line(p, d);
    }
    Ok(text)
}

/// First line of the comment header of a spline file.
pub const SPLINE_FORMAT_TAG: &str = "spline-fitter B-spline v2";

/// A spline file: degree, control points and knots of every section.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SplineFile {
    pub name: String,
    pub degree: Option<usize>,
    pub control_points: Vec<Vec<Vec2>>,
    /// One knot vector per section (open uniform when absent).
    pub knots: Option<Vec<Vec<f64>>>,
    /// Junction continuity labels (`G2`, `C1`, ...).
    pub continuity: Option<Vec<String>>,
}

/// Writes the control points of all sections (each junction point once)
/// with the degree, counts, knots and continuity in `#` comment lines, so
/// the file still reads as a plain point list.
pub fn export_spline_data(path: &Path, spline: &SplineFile, precision: Option<i32>) -> Result<()> {
    write_file(path, &spline_data_text(spline, precision)?)
}

/// The text [`export_spline_data`] writes.
pub fn spline_data_text(spline: &SplineFile, precision: Option<i32>) -> Result<String> {
    let sections = &spline.control_points;
    if sections.iter().all(Vec::is_empty) {
        bail!("{}", i18n::t("core-export-no-control-points"));
    }
    let Some(degree) = spline.degree else { bail!("{}", i18n::t("core-export-no-degree")) };
    let knots = match &spline.knots {
        Some(k) => k.clone(),
        None => sections.iter().map(|c| open_uniform_knots(degree, c.len())).collect::<Result<_>>()?,
    };
    if knots.len() != sections.len() {
        bail!("{}", i18n::t("core-export-knot-vectors"));
    }
    if knots.iter().zip(sections).any(|(k, c)| k.len() != c.len() + degree + 1) {
        bail!("{}", i18n::t("core-export-knot-length"));
    }
    let d = decimals(precision);
    let mut text = String::new();
    if !spline.name.is_empty() {
        text += &format!("{}\n", name_line(&spline.name));
    }
    text += &format!("# {SPLINE_FORMAT_TAG}\n# degree {degree}\n# sections {}\n", sections.len());
    if let Some(labels) = spline.continuity.as_ref().filter(|c| !c.is_empty()) {
        text += &format!("# continuity {}\n", labels.join(" "));
    }
    for (i, (control, k)) in sections.iter().zip(&knots).enumerate() {
        let values: Vec<String> = k.iter().map(|&v| shortest(v)).collect();
        text += &format!("# section {} control_points {}\n# knots {} {}\n", i + 1, control.len(), i + 1, values.join(" "));
    }
    for (i, control) in sections.iter().enumerate() {
        for &p in &control[usize::from(i > 0)..] {
            text += &point_line(p, d);
        }
    }
    Ok(text)
}

/// Reads a file written by [`export_spline_data`]. Files from before the
/// header was written hold only points: one section, with the degree from
/// a `.deg{N}.` part of the file name if there is one.
pub fn parse_spline_data(path: &Path) -> Result<SplineFile> {
    let text = read_text(path)?;
    let mut spline = SplineFile::default();
    let mut counts: BTreeMap<i64, usize> = BTreeMap::new();
    let mut knots: BTreeMap<i64, Vec<f64>> = BTreeMap::new();
    let mut points: Vec<Vec2> = Vec::new();
    let mut first_line: Option<String> = None;
    for line in split_lines(&text) {
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        let is_first = first_line.is_none();
        if is_first {
            first_line = Some(text.to_string());
        }
        if let Some(comment) = text.strip_prefix('#') {
            let words: Vec<&str> = comment.split_whitespace().collect();
            let int = |w: &str| w.parse::<i64>().ok();
            match words.as_slice() {
                ["degree", d, ..] => spline.degree = d.parse().ok(),
                ["section", i, "control_points", n, ..] => {
                    if let (Some(i), Some(n)) = (int(i), n.parse().ok()) {
                        counts.insert(i, n);
                    }
                }
                ["knots", i, values @ ..] if !values.is_empty() => {
                    let parsed: Option<Vec<f64>> = values.iter().map(|v| v.parse().ok()).collect();
                    if let (Some(i), Some(parsed)) = (int(i), parsed) {
                        knots.insert(i, parsed);
                    }
                }
                ["continuity", labels @ ..] if !labels.is_empty() => {
                    spline.continuity = Some(labels.iter().map(|s| s.to_string()).collect());
                }
                _ => {}
            }
            continue;
        }
        let parts: Vec<&str> = text.split_whitespace().collect();
        match (parts.first().and_then(|v| parse_number(v)), parts.get(1).and_then(|v| parse_number(v))) {
            (Some(x), Some(y)) => points.push(Vec2::new(x, y)),
            _ if is_first => spline.name = one_line(&name_of_line(text)),
            _ => {}
        }
    }
    if spline.degree.is_none() {
        let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let re = regex::Regex::new(r"\.deg(\d+)\.").unwrap();
        spline.degree = re.captures(&file_name).and_then(|c| c[1].parse().ok());
    }
    if counts.is_empty() {
        spline.control_points = vec![points];
        return Ok(spline);
    }
    let expected = counts.values().sum::<usize>() + 1 - counts.len();
    let first_line = first_line.unwrap_or_default();
    if spline.name.is_empty() && points.len() == expected + 1 && !first_line.starts_with('#') {
        // A name that reads as a point, like "0012 64": one point too many.
        spline.name = one_line(&first_line);
        points.remove(0);
    }
    let mut offset = 0;
    for (k, &n) in counts.values().enumerate() {
        let take = if k == 0 { n } else { n.saturating_sub(1) };
        let end = (offset + take).min(points.len());
        let mut section: Vec<Vec2> = match spline.control_points.last() {
            Some(previous) if k > 0 => vec![previous[previous.len() - 1]],
            _ => vec![],
        };
        section.extend_from_slice(&points[offset..end]);
        spline.control_points.push(section);
        offset += take;
    }
    if offset != points.len() {
        bail!(
            "{}",
            i18n::tf(
                "core-spline-file-count",
                &[
                    ("path", path.display().to_string().into()),
                    ("expected", crate::formatting::whole(offset as u64)),
                    ("found", crate::formatting::whole(points.len() as u64))
                ]
            )
        );
    }
    if knots.len() == counts.len() && knots.keys().eq(counts.keys()) {
        spline.knots = Some(knots.into_values().collect());
    }
    Ok(spline)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }

    #[test]
    fn precision_and_fields() {
        assert_eq!(get_precision("0.0123"), 4);
        assert_eq!(get_precision("1.2346e-03"), 7);
        assert_eq!(get_precision("1.23e+01"), 1);
        assert_eq!(get_precision("5"), 0);
        assert_eq!(number_fields("0.95000-0.01200"), ["0.95000", "-0.01200"]);
        assert_eq!(number_fields("0,5 0,01"), ["0.5", "0.01"]);
        assert_eq!(number_fields("1.0, 0.5"), ["1.0", "0.5"]);
        assert_eq!(number_fields("1.0D-03 2.5d+00"), ["1.0e-03", "2.5e+00"]);
        assert_eq!(number_fields("(1.0; \"2.0\")"), ["1.0", "2.0"]);
        assert_eq!(number_fields("() 1"), ["", "1"]);
        assert_eq!(scaled_precision(4, 0.01), 6);
        assert_eq!(scaled_precision(5, 0.5), 5);
        assert_eq!(scaled_precision(6, 1.0 / 0.98), 6);
    }

    /// A line of plain numbers between spaces is read as `number_fields`
    /// reads any line: the same point, written the same way.
    #[test]
    fn plain_lines_read_as_any_line() {
        let slow = |line: &str| {
            let fields = number_fields(line);
            let (x, y) = (fields.first().and_then(|f| parse_number(f))?, fields.get(1).and_then(|f| parse_number(f))?);
            Some((Vec2::new(x, y), [Written::of(&fields[0]), Written::of(&fields[1])]))
        };
        for line in [
            "1.00000 0.00126",
            "  0.5\t-0.0500  ",
            "1.2346E-01 -4.1e+2 7",
            "0.95000-0.01200",
            "1.0 -0.5",
            "+.5 -.25",
            "1.0 e",
            "-",
            "1e5 2",
            "1.0D-03 2.5d+00",
            "0,5 0,01",
            "x y",
            "1.0",
        ] {
            assert_eq!(coordinate_pair(line), slow(line), "{line:?}");
            assert_eq!(is_plain(line), !["0.95000-0.01200", "1.0D-03 2.5d+00", "0,5 0,01", "x y"].contains(&line), "{line:?}");
        }
        assert_eq!(Written::of("1.2300e-01"), Written { used: 3, scientific: Some(5) });
        assert_eq!(Written::of("0.99956000"), Written { used: 5, scientific: None });
        assert_eq!(Written::of("1.0D-03"), Written { used: 3, scientific: Some(4) });
    }

    /// Trailing zeros are padding unless another number fills that place:
    /// the file has the most decimals any number uses.
    #[test]
    fn decimals_are_those_the_values_use() {
        assert_eq!(file_precision(&["0.99956000", "0.01230000", "1.00000000"]), 5);
        assert_eq!(file_precision(&["0.99956000", "0.01234560", "0.50000000"]), 7);
        assert_eq!(file_precision(&["1.0000", "0.0000"]), 0);
        assert_eq!(file_precision(&["1.", "0.5", "0.250"]), 2);
        assert_eq!(file_precision(&["-0.0500", "0.0010"]), 3);
        // E-notation: the decimals used too, but no more than the coarsest
        // number's significant digits give.
        assert_eq!(file_precision(&["1.2300e-01", "4.5000e-01"]), 3);
        assert_eq!(file_precision(&["1.0000E+00", "1.2346E-01", "4.1234E-03"]), 4);
        // Mixed: a padded plain number does not hide what the others fill.
        assert_eq!(file_precision(&["0.12000", "1.2300e-01"]), 3);
        assert_eq!(file_precision(&["1.00000", "0.00000", "1.2346E-01", "9.8765E-01"]), 5);
        // A number in e-notation among plain decimals decides nothing:
        // neither the noise cos(pi/2) prints as, nor a small value of few
        // digits (review finding 275).
        assert_eq!(file_precision(&["0.123456", "6.123233995736766e-17", "0.5"]), 6);
        assert_eq!(file_precision(&["0.12345600", "6.123233995736766e-17", "0.50000000"]), 6);
        assert_eq!(file_precision(&["0.123456", "5e-05", "0.5"]), 6);
        // Of a column of each notation neither is a stray: x to one
        // decimal is no grid of y.
        assert_eq!(file_precision(&["0.1", "1.2346e-02", "0.2", "2.3457e-02", "1.0", "0.0000e+00"]), 4);
        assert_eq!(file_precision(&["0.1", "1.2346e-02", "0.2", "2.3457e-02"]), 6);
    }

    /// The same of a whole file of 6 decimals (review finding 275).
    #[test]
    fn a_value_in_e_notation_leaves_the_files_decimals() {
        let points = naca0012_of(15);
        for (at, value) in [(7, "6.123233995736766e-17"), (3, "5e-05"), (3, "5E-05")] {
            let line = |(i, q): (usize, &Vec2)| if i == at { format!("{:.6} {value}\n", q.x) } else { format!("{:.6} {:.6}\n", q.x, q.y) };
            let a = parse(&format!("t\n{}", points.iter().enumerate().map(line).collect::<String>()));
            assert_eq!(a.read_precision(), 6, "{value}");
        }
    }

    /// A mistyped point the reader removes is no digit of the data: the
    /// decimals are those of the points kept.
    #[test]
    fn a_removed_point_does_not_set_the_decimals() {
        let mut text = String::from("t\n");
        for (i, q) in naca0012_of(15).iter().enumerate() {
            let y = if i == 6 { q.y - 0.2 } else { q.y };
            if i == 6 {
                text += &format!("{:.5} {:.7}\n", q.x, y + 0.0000012);
            } else {
                text += &format!("{:.5} {:.5}\n", q.x, y);
            }
        }
        let a = parse(&text);
        assert_eq!(a.cleanup.findings.len(), 1, "{:?}", a.cleanup.findings);
        assert_eq!((a.read_precision(), a.precision), (7, 5));
        assert_eq!(a.as_read(LoadFrame::default()).1, 7);
    }

    fn parse(text: &str) -> ParsedAirfoil {
        parse_airfoil_text(text, Some("f")).unwrap()
    }

    const NORMALIZE: LoadFrame = LoadFrame { normalize: true, align: false };
    const ALIGN: LoadFrame = LoadFrame { normalize: false, align: true };
    const BOTH: LoadFrame = LoadFrame { normalize: true, align: true };

    #[test]
    fn acceptance_parsing() {
        let unit = vec![p(1.0, 0.0), p(0.5, 0.05), p(0.0, 0.0), p(0.5, -0.05), p(1.0, 0.0)];
        let a = parse("NACA test\n1.0000 0.0000\n0.5000 0.0500\n0.0000 0.0000\n0.5000 -0.0500\n1.0000 0.0000\n");
        // Written with 4 decimals, but no value fills more than 2.
        assert_eq!((a.name.as_deref(), &a.coords, a.precision), (Some("NACA test"), &unit, 2));
        // At unit chord already, from (0, 0) to (1, 0): the map leaves
        // the values as written, whatever the frame.
        for frame in [NORMALIZE, ALIGN, BOTH] {
            assert_eq!(a.corrected(frame), (unit.clone(), 2));
        }
        // In percent of the chord: where the file has it, in whole numbers,
        // unless normalized.
        let b = parse("NACA test\n100 0\n50 5\n0 0\n50 -5\n100 0\n");
        let percent = vec![p(100.0, 0.0), p(50.0, 5.0), p(0.0, 0.0), p(50.0, -5.0), p(100.0, 0.0)];
        assert_eq!((&b.coords, b.precision), (&percent, 0));
        assert_eq!(b.corrected(NORMALIZE), (unit.clone(), 2));
        let c = parse("T\n3 3\n0 0\n0.5 0.06\n1 0\n0 0\n0.5 -0.05\n1 0\n");
        assert_eq!(c.name.as_deref(), Some("T"));
        assert_eq!(c.coords, vec![p(1.0, 0.0), p(0.5, 0.06), p(0.0, 0.0), p(0.5, -0.05), p(1.0, 0.0)]);
        assert_eq!(c.precision, 2);
        let d = parse("0012 64\n1 0\n0.5 0.06\n0 0\n0.5 -0.06\n1 0\n");
        assert_eq!((d.name.as_deref(), d.coords.len(), d.precision), (Some("0012 64"), 5, 2));
        let e = parse("#c\n\\#name\n1 0\n0.5 0.06\n0 0\n0.5 -0.06\n1 0\n");
        assert_eq!(e.name.as_deref(), Some("#name"));
        let f = parse("x\n2 0.2\n1 0.1\n0 0\n1 -0.1\n2 -0.2\n");
        assert_eq!(f.coords, vec![p(2.0, 0.2), p(1.0, 0.1), p(0.0, 0.0), p(1.0, -0.1), p(2.0, -0.2)]);
        assert_eq!(f.precision, 1);
        assert_eq!(f.corrected(NORMALIZE), (vec![p(1.0, 0.1), p(0.5, 0.05), p(0.0, 0.0), p(0.5, -0.05), p(1.0, -0.1)], 1));
        assert!(parse_airfoil_text("# nothing\n\n", None).is_none());
    }

    /// The text of an outline written with `decimals` decimals.
    fn text_of(points: &[Vec2], decimals: usize) -> String {
        points.iter().fold(String::from("t\n"), |t, q| t + &format!("{:.*} {:.*}\n", decimals, q.x, decimals, q.y))
    }

    /// A NACA 0012 of `chord` in the file's units, turned by `angle` about
    /// its leading edge, which is at `at`, written with 3 decimals.
    fn tilted(chord: f64, angle: f64, at: Vec2) -> (ParsedAirfoil, Vec<Vec2>) {
        let (sin, cos) = angle.sin_cos();
        let points: Vec<Vec2> = naca0012_of(30).iter().map(|q| at + chord * p(cos * q.x - sin * q.y, sin * q.x + cos * q.y)).collect();
        let text = text_of(&points, 3);
        let parsed = parse(&text);
        let rounded = parsed.read_points.clone();
        (parsed, rounded)
    }

    /// Align turns an outline about its leading edge, the point farthest
    /// from the trailing-edge midpoint, until the chord is level; its units
    /// and decimals stay.
    #[test]
    fn align_levels_the_chord() {
        let (a, read) = tilted(250.0, 0.2, p(40.0, -12.0));
        assert_eq!((&a.coords, a.precision), (&read, 3));
        let (points, precision) = a.corrected(ALIGN);
        assert_eq!(precision, 3);
        let chord = Chord::of(&points).unwrap();
        let before = Chord::of(&read).unwrap();
        assert_eq!(chord.leading, before.leading);
        assert!((chord.trailing.y - chord.leading.y).abs() < 1e-12 * 250.0, "{chord:?}");
        assert!(chord.trailing.x > chord.leading.x && (chord.length() - before.length()).abs() < 1e-12 * 250.0);
        // Lengths are kept: a turn.
        for (q, r) in points.iter().zip(&read) {
            assert!((((q - chord.leading).norm()) - (r - before.leading).norm()).abs() < 1e-12 * 250.0);
        }
    }

    /// A checked box is applied exactly, whatever the outline: tilted and
    /// moved, in millimetres, in percent, cambered (a NACA 4424's point
    /// farthest from the trailing edge lies 0.014 chords above its
    /// designer's (0, 0), 0.8 degree off its designer's chord line), or at
    /// unit chord already. With both boxes that farthest point lands on
    /// (0, 0) and the trailing-edge midpoint on (1, 0); Align alone levels
    /// them about that point, and Normalize alone puts it on (0, 0) with
    /// the chord 1 long; to the rounding of f64.
    #[test]
    fn a_checked_box_places_the_chord_exactly() {
        for code in ["0012", "2412", "4415", "4424", "6418"] {
            let unit = bspline_varpro::airfoil::Naca4::new(code, true).unwrap().points(61);
            let map = |f: &dyn Fn(Vec2) -> Vec2| unit.iter().map(|&q| f(q)).collect::<Vec<_>>();
            let (sin, cos) = 0.3f64.sin_cos();
            let cases = [
                ("as drawn", map(&|q| q), 1.0),
                ("tilted and moved", map(&|q| p(0.4, -0.12) + p(cos * q.x - sin * q.y, sin * q.x + cos * q.y)), 1.0),
                ("millimetres", map(&|q| q * 250.0 + p(30.0, 5.0)), 250.0),
                ("tilted millimetres", map(&|q| p(40.0, -12.0) + 250.0 * p(cos * q.x - sin * q.y, sin * q.x + cos * q.y)), 250.0),
                ("percent", map(&|q| q * 100.0), 100.0),
            ];
            for (what, points, size) in cases {
                let a = parse(&text_of(&points, 6));
                let read = Chord::of(&a.coords).unwrap();
                let (both, _) = a.corrected(BOTH);
                let chord = Chord::of(&both).unwrap();
                assert!(chord.leading.norm() < 1e-12 && (chord.trailing - p(1.0, 0.0)).norm() < 1e-12, "{code} {what}: {chord:?}");
                let (aligned, _) = a.corrected(ALIGN);
                let chord = Chord::of(&aligned).unwrap();
                assert_eq!(chord.leading, read.leading, "{code} {what}");
                assert!((chord.trailing.y - chord.leading.y).abs() < 1e-12 * size && chord.trailing.x > chord.leading.x, "{code} {what}: {chord:?}");
                let (normalized, _) = a.corrected(NORMALIZE);
                let chord = Chord::of(&normalized).unwrap();
                assert!(chord.leading.norm() < 1e-12 && (chord.length() - 1.0).abs() < 1e-12, "{code} {what}: {chord:?}");
            }
        }
    }

    /// Normalize moves the leading edge to (0, 0) and scales the chord to
    /// 1; on a tilted outline it keeps the tilt, and with Align the chord
    /// runs from (0, 0) to (1, 0). The decimals scale with the points.
    #[test]
    fn normalize_gives_a_unit_chord_turned_or_not() {
        let (a, read) = tilted(250.0, 0.2, p(40.0, -12.0));
        let (points, precision) = a.corrected(NORMALIZE);
        // 3 decimals of a chord of 250: 5.4 at unit chord.
        assert_eq!(precision, scaled_precision(3, 1.0 / Chord::of(&read).unwrap().length()));
        assert_eq!(precision, 5);
        let chord = Chord::of(&points).unwrap();
        assert_eq!(chord.leading, p(0.0, 0.0));
        assert!((chord.length() - 1.0).abs() < 1e-14, "{chord:?}");
        assert!((chord.direction() - p(0.2f64.cos(), 0.2f64.sin())).norm() < 1e-4, "{chord:?}");
        let (points, both) = a.corrected(BOTH);
        let chord = Chord::of(&points).unwrap();
        assert_eq!((chord.leading, both), (p(0.0, 0.0), precision));
        assert!((chord.trailing - p(1.0, 0.0)).norm() < 1e-14, "{chord:?}");
        // The same outline level, in percent: divided by 100 first; its
        // farthest point is at (0, 0) and its trailing edge at (1, 0)
        // then, so the map leaves the values as divided.
        let (b, read) = tilted(100.0, 0.0, p(0.0, 0.0));
        let (points, precision) = b.corrected(NORMALIZE);
        assert_eq!(precision, 5);
        assert!(points.iter().zip(&read).all(|(q, r)| *q == r / 100.0));
    }

    /// A file listed from the nose has its first and last point beside the
    /// nose: the trailing-edge midpoint is there, and the farthest point
    /// from it the trailing edge. Normalize scales it by its length, not
    /// by the gap at the nose.
    #[test]
    fn a_file_that_starts_at_the_nose_keeps_its_size() {
        let naca: Vec<Vec2> = naca0012_of(30).iter().map(|q| q * 100.0).collect();
        let le = naca.len() / 2;
        let nose_first: Vec<Vec2> = naca[le..].iter().chain(&naca[1..le]).copied().collect();
        let a = parse(&text_of(&nose_first, 4));
        let (points, _) = a.corrected(NORMALIZE);
        let size = points.iter().fold(0.0f64, |m, q| m.max(q.norm()));
        assert!((0.9..1.1).contains(&size), "{size}");
        assert_eq!(Chord::of(&points).unwrap().leading, p(0.0, 0.0));
    }

    /// The placement maps every point read, a removed one too, to where it
    /// loads: the points kept go where they load.
    #[test]
    fn the_placement_maps_every_point_read() {
        let (_, read) = tilted(250.0, 0.2, p(40.0, -12.0));
        let mut points = read.clone();
        points.push(p(0.0, 0.0));
        let a = parse(&text_of(&points, 3));
        assert_eq!(a.cleanup.findings.len(), 1, "{:?}", a.cleanup.findings);
        for frame in [LoadFrame::default(), NORMALIZE, ALIGN, BOTH] {
            for accept in [[true], [false]] {
                let placement = a.placement(&accept, frame);
                let (loaded, _) = a.with_corrections(&accept, frame);
                let kept = if accept[0] { &a.read_points[..read.len()] } else { &a.read_points[..] };
                assert_eq!(loaded, kept.iter().map(|&q| placement.apply(q)).collect::<Vec<_>>(), "{frame:?} {accept:?}");
            }
            assert_eq!(a.placement(&[true], frame).is_identity(), frame == LoadFrame::default());
        }
    }

    /// A NACA 0012 outline in Selig order, the leading edge once.
    fn naca0012() -> Vec<Vec2> {
        naca0012_of(15)
    }

    /// A NACA 0012 outline of `n` steps a side, spaced finer at the ends.
    fn naca0012_of(n: usize) -> Vec<Vec2> {
        let half = |x: f64| 0.6 * (0.2969 * x.sqrt() - 0.126 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - 0.1036 * x.powi(4));
        let xs: Vec<f64> = (0..=n).map(|i| 0.5 * (1.0 - (std::f64::consts::PI * i as f64 / n as f64).cos())).collect();
        sides(&xs, half, |x| -half(x))
    }

    /// An outline in Selig order with its sides at `xs` (from 0 to 1).
    fn sides(xs: &[f64], upper: impl Fn(f64) -> f64, lower: impl Fn(f64) -> f64) -> Vec<Vec2> {
        xs.iter().rev().map(|&x| p(x, upper(x))).chain(xs[1..].iter().map(|&x| p(x, lower(x)))).collect()
    }

    #[test]
    fn clean_outline_removes_file_mistakes() {
        let good = naca0012();
        let le = good.len() / 2;
        assert_eq!(clean_outline(good.clone()), (good.clone(), Cleanup::default()));
        let with = |edit: &dyn Fn(&mut Vec<Vec2>)| {
            let mut pts = good.clone();
            edit(&mut pts);
            clean_outline(pts)
        };
        // The leading edge written twice (BigFoil files).
        let (pts, c) = with(&|v| v.insert(le, v[le]));
        assert_eq!((pts, c.removed_by(|m| matches!(m, Mistake::Repeated { .. }))), (good.clone(), 1));
        // A stray `0 0` after the closing trailing edge (hn374): only the
        // stray goes, and a closing point back at the trailing edge stays.
        let (pts, c) = with(&|v| v.push(p(0.0, 0.0)));
        assert_eq!((pts, c.removed_by(|m| *m == Mistake::AfterTrailingEdge)), (good.clone(), 1));
        // Padding rows after it, left of the leading edge (rs001t).
        let (pts, c) = with(&|v| v.extend([p(-0.1, 0.0); 30]));
        assert_eq!((pts, c.removed_by(|m| *m == Mistake::AfterTrailingEdge), c.removed_by(|m| matches!(m, Mistake::Repeated { .. }))), (good.clone(), 1, 29));
        // A stray `0 0` and a point stepping back (nm26-3), the nose just off x = 0.
        let shifted: Vec<Vec2> = good.iter().map(|q| q + p(1e-5, 0.0)).collect();
        let mut v = shifted.clone();
        v.extend([p(0.0, 0.0), p(0.9999, -1e-4)]);
        assert_eq!(clean_outline(v).0, shifted);
        // The whole outline twice (mh28).
        let (pts, c) = with(&|v| v.extend(good.clone()));
        assert_eq!((pts, c.removed_by(|m| matches!(m, Mistake::RepeatedOutline { .. }))), (good.clone(), good.len() - 1));
        // Twice, with an open trailing edge: the one outline, still open.
        let mut open = good.clone();
        let last = open.len() - 1;
        (open[0].y, open[last].y) = (0.001, -0.001);
        let twice: Vec<Vec2> = open.iter().chain(&open).copied().collect();
        let (pts, c) = clean_outline(twice);
        assert_eq!((pts, c.removed_by(|m| matches!(m, Mistake::RepeatedOutline { .. }))), (open.clone(), open.len()));
        // Three and four times, open and closed (review finding 221).
        for times in [3, 4] {
            for one in [&open, &good] {
                let (pts, _) = clean_outline(one.repeat(times));
                assert_eq!(&pts, one, "{times} times");
            }
        }
        // A far point between two copies of the leading edge (e850).
        let (pts, c) = with(&|v| v.splice(le + 1..le + 1, [p(1.006, -0.0015), v[le]]).for_each(drop));
        assert_eq!((pts, c.removed_by(|m| *m == Mistake::Spike), c.removed_by(|m| matches!(m, Mistake::Repeated { .. }))), (good.clone(), 1, 1));
        // A mistyped upper point near the nose (goe451: y written as 0).
        let (pts, c) = with(&|v| v[le - 2].y = 0.0);
        let mut expected = good.clone();
        expected.remove(le - 2);
        assert_eq!((pts, c.removed_by(|m| *m == Mistake::Spike)), (expected, 1));
        // The sharp nose of a thin wedge is its nose, not a mistyped
        // point: without it the sides would be joined by a blunt front.
        let wedge: Vec<Vec2> = (0..=100).rev().map(|i| i as f64 / 100.0).map(|x| p(x, 0.04 * x.min(1.0 - x)))
            .chain((1..=100).map(|i| i as f64 / 100.0).map(|x| p(x, -0.04 * x.min(1.0 - x))))
            .collect();
        assert_eq!(clean_outline(wedge.clone()), (wedge, Cleanup::default()));
        // A blunt trailing edge closed back to its middle keeps its closing point.
        let mut blunt = good.clone();
        let (first, last) = (blunt.len() - 1, 0);
        blunt[first].y = -0.005;
        blunt[last].y = 0.005;
        blunt.push(p(1.0, 0.0));
        assert_eq!(clean_outline(blunt.clone()).0, blunt);
        // The parser cleans what it reads, tells the lines, and keeps the
        // points as read.
        let a = parse("t\n1 0\n0.5 0.06\n0 0\n# c\n0 0\n0.5 -0.06\n1 0\n0 0\n");
        assert_eq!(a.coords.len(), 5);
        let found: Vec<(Mistake, Option<usize>)> = a.cleanup.findings.iter().map(|f| (f.mistake, f.line)).collect();
        assert_eq!(found, [(Mistake::Repeated { times: 1 }, Some(6)), (Mistake::AfterTrailingEdge, Some(9))]);
        assert_eq!(a.cleanup.findings[1].description(), "A stray point after the closing trailing edge");
        let file = LoadFrame::default();
        assert_eq!(a.as_read(file).0.len(), 7);
        assert_eq!(a.with_corrections(&[true, false], file).0.len(), 6);
        assert_eq!(a.with_corrections(&[false, true], file).0.len(), 6);
        assert_eq!(a.with_corrections(&[true, true], file), (a.coords.clone(), a.precision));
        assert_eq!(a.cleanup.findings.iter().map(|f| f.removes.clone()).collect::<Vec<_>>(), [vec![3], vec![6]]);
        // Lednicer files tell the lines too (upper surface read backwards).
        let l = parse("t\n3 3\n0 0\n0.5 0.06\n1 0\n0 0\n0.5 -0.05\n0.5 -0.05\n1 0\n");
        assert_eq!(l.cleanup.findings.iter().map(|f| f.line).collect::<Vec<_>>(), [Some(8)]);
    }

    /// The start of a list found again at its end is the longest there is, as
    /// comparing the list with itself at every distance finds it.
    #[test]
    fn a_repeated_start_is_the_longest() {
        for len in 1..=9u32 {
            for code in 0..3usize.pow(len) {
                let items: Vec<usize> = (0..len).map(|k| code / 3usize.pow(k) % 3).collect();
                let n = items.len();
                let longest = (1..n).find(|p| items[*p..] == items[..n - p]).map_or(0, |p| n - p);
                assert_eq!(repeated_start(&items, |a, b| a == b), longest, "{items:?}");
            }
        }
    }

    /// The time to clean an outline grows with its points, not with their
    /// square: of points that go to and fro between two places and end at a
    /// third, and of an outline with thousands of mistyped points. The
    /// bound is far above what either takes (review finding 439).
    #[test]
    fn a_long_outline_is_cleaned_in_step_with_its_points() {
        let start = std::time::Instant::now();
        let mut to_and_fro: Vec<Vec2> = (0..200_000).map(|i| p(f64::from(i % 2), 0.0)).collect();
        to_and_fro.push(p(0.5, 0.5));
        assert_eq!(clean_outline(to_and_fro.clone()).0.len(), to_and_fro.len());
        let n = 80_000;
        let round: Vec<Vec2> = (0..n)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / f64::from(n);
                let r = if i % 8 == 4 { 0.45 } else { 0.5 };
                p(0.5 + r * a.cos(), r * a.sin())
            })
            .collect();
        let (kept, cleanup) = clean_outline(round);
        assert_eq!((kept.len(), cleanup.removed_by(|m| *m == Mistake::Spike)), (70_000, 10_000));
        let took = start.elapsed().as_secs_f64();
        assert!(took < 5.0, "{took} s");
    }

    #[test]
    fn clean_outline_finds_spikes_to_either_side() {
        // 40 steps a side, as airfoil files often have.
        let good = naca0012_of(40);
        let le = 40;
        let spikes = |pts: Vec<Vec2>| {
            let (kept, c) = clean_outline(pts);
            (kept, c.findings.iter().map(|f| (f.mistake, f.index)).collect::<Vec<_>>())
        };
        let without = |k: usize| good.iter().enumerate().filter(|&(i, _)| i != k).map(|(_, q)| *q).collect::<Vec<_>>();
        // The point and the y written for it.
        let cases = [
            // Out of the outline: a lower point near the nose written
            // -0.249854 for -0.049854, and an upper one at mid-chord.
            ("out of the lower side", le + 9, good[le + 9].y - 0.2),
            ("out of the upper side", le - 20, good[le - 20].y + 0.2),
            // Into it: a digit dropped (-0.0053 for -0.0529), and a
            // nose point's y written as 0 (goe451).
            ("into the lower side", le + 20, good[le + 20].y / 10.0),
            ("into the upper side", le - 3, 0.0),
        ];
        for (what, k, y) in cases {
            let mut pts = good.clone();
            pts[k].y = y;
            assert_eq!(spikes(pts), (without(k), vec![(Mistake::Spike, k)]), "{what}");
        }

        // Corners of the shape turn the outline one way only, however
        // sharply, and are kept on either side of the outline.
        let xs: Vec<f64> = (0..=50).map(|i| i as f64 / 50.0).collect();
        // A sharp nose turning the outline a quarter turn.
        let lens = sides(&xs, |x| x * (1.0 - x), |x| -x * (1.0 - x));
        assert_eq!(spikes(lens.clone()), (lens, vec![]));
        // The corners of a blunt trailing edge closed through its middle.
        let blunt: Vec<Vec2> = [p(1.0, 0.0), p(1.0, 0.01)]
            .into_iter()
            .chain(sides(&xs, |x| 0.2 * x * (1.0 - x) + 0.02 * x, |x| -0.2 * x * (1.0 - x) - 0.02 * x))
            .chain([p(1.0, -0.01), p(1.0, 0.0)])
            .collect();
        assert_eq!(spikes(blunt.clone()), (blunt, vec![]));
        // A sharp nose whose sides bend in a little behind it: the points
        // beside it turn slightly the other way, but without it they would
        // be corners, so it is a point of the shape.
        let hollow = sides(&xs, |x| x * (1.0 - x) * (0.2 + 0.5 * x), |x| -x * (1.0 - x) * (0.1 + 0.4 * x));
        assert_eq!(spikes(hollow.clone()), (hollow, vec![]));
    }

    /// In a line without a dot that has two fields or more, a comma before
    /// a digit is a decimal comma, between two digits or where it begins a
    /// number; every other comma separates, so whole numbers between " , "
    /// are read (review finding 189).
    #[test]
    fn in_a_line_without_a_dot_a_comma_before_a_digit_is_a_decimal_comma() {
        assert_eq!(number_fields("1 , 0"), ["1", "0"]);
        assert_eq!(number_fields("1, 0"), ["1", "0"]);
        assert_eq!(number_fields("0,5 0,01"), ["0.5", "0.01"]);
        assert_eq!(number_fields("1,0, 0,5"), ["1.0", "0.5"]);
        assert_eq!(number_fields("0.9938 , 0.0009"), ["0.9938", "0.0009"]);
        assert_eq!(number_fields("1,0"), ["1", "0"]);
        assert_eq!(number_fields("1 0,5"), ["1", "0.5"]);
        // A decimal comma that begins a number, also after a sign.
        assert_eq!(number_fields(",5 ,01"), [".5", ".01"]);
        assert_eq!(number_fields("-,5 ,01"), ["-.5", ".01"]);
        assert_eq!(number_fields("0,5 ,25"), ["0.5", ".25"]);
        assert_eq!(number_fields(",5;,01"), [".5", ".01"]);
        // Whole numbers between " , " are points of the outline: both ends
        // of the trailing edge and the nose.
        let a = parse("t\n1 , 0\n0.5 , 0.06\n0 , 0\n0.5 , -0.06\n1 , 0\n");
        assert_eq!(a.coords, vec![p(1.0, 0.0), p(0.5, 0.06), p(0.0, 0.0), p(0.5, -0.06), p(1.0, 0.0)]);
        let a = parse("t\n1 0\n,5 ,06\n0 0\n,5 -,06\n1 0\n");
        assert_eq!(a.coords, vec![p(1.0, 0.0), p(0.5, 0.06), p(0.0, 0.0), p(0.5, -0.06), p(1.0, 0.0)]);
    }

    /// A minus sign or an en dash, as tables on web pages and in PDFs print
    /// the minus, is a minus (review finding 188).
    #[test]
    fn minus_signs_as_tables_print_them() {
        assert_eq!(number_fields("\u{2212}0.5 \u{2013}0.01"), ["-0.5", "-0.01"]);
        assert_eq!(number_fields("0.95000\u{2212}0.01200"), ["0.95000", "-0.01200"]);
        assert_eq!(number_fields("\u{2212}0,5 0,01"), ["-0.5", "0.01"]);
        let minus = parse("t\n1.0000 0.0013\n0.5000 0.0600\n0.0000 0.0000\n0.5000 \u{2212}0.0600\n1.0000 \u{2013}0.0013\n");
        assert_eq!(minus.coords, vec![p(1.0, 0.0013), p(0.5, 0.06), p(0.0, 0.0), p(0.5, -0.06), p(1.0, -0.0013)]);
        assert_eq!(minus.precision, 4);
    }

    /// A line after the first point that holds a digit but gives no point
    /// is kept by its number, so the load window can say that it is left
    /// out: a letter O for a zero, a lone number, prose with a date after
    /// the points. Lines before the first point (the name, comments) and
    /// lines without a digit (a fraction sign is none) are not (review finding 188).
    #[test]
    fn lines_with_digits_but_no_point_are_named() {
        let a = parse("NACA 0012, 2nd try\nRe 100000\n1 0\n0.5 0.06\nO.0000 0.0000\n0.5 -0.06\nlower 2\n1 0\n0.25\nlower surface\nDrawn 9/11/14\n\u{bd} chord\n");
        assert_eq!(a.skipped_lines, [5, 7, 9, 11]);
        assert_eq!(a.coords.len(), 4);
        assert!(parse("t\n1 0\n0.5 0.06\n0 0\n0.5 -0.06\n1 0\n").skipped_lines.is_empty());
        // A name that reads as numbers and a Lednicer header are no points:
        // the lines after them and before the first point are not named.
        let named = parse("0012 12\nGenerated 2024\n1 0\n0.5 0.06\n0 0\n0.5 -0.06\n1 0\n");
        assert_eq!((named.name.as_deref(), named.coords.len(), named.skipped_lines), (Some("0012 12"), 5, vec![]));
        let lednicer = parse("NACA 0012\n3. 3.\nupper surface 1\n0 0\n0.5 0.06\n1 0\n0 0\n0.5 -0.06\n1 0\nlower 2\n");
        assert_eq!((lednicer.coords.len(), lednicer.skipped_lines), (5, vec![10]));
    }

    /// The points of a NACA 00tt outline of `thickness` that turns by
    /// `step` degrees from one to the next, from its trailing edge round the
    /// nose and back: they crowd at the nose, and the rear of each side is a
    /// few long steps. Its trailing edge is sharp, or `blunt` as the
    /// four-digit formula has it, (1, 0.0105 thickness).
    fn turning_polyline(thickness: f64, step: f64, blunt: bool) -> Vec<Vec2> {
        let a4 = if blunt { -0.1015 } else { -0.1036 };
        let t = 5.0 * thickness;
        let thick = |x: f64| t * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) + a4 * x.powi(4));
        let slope = |x: f64| {
            (t * (0.2969 * 0.5 / x.sqrt() - 0.1260 - 2.0 * 0.3516 * x + 3.0 * 0.2843 * x * x + 4.0 * a4 * x.powi(3))).atan().to_degrees()
        };
        let mut upper = vec![p(0.0, 0.0)];
        let (mut angle, mut x) = (90.0, 1e-9);
        while x < 1.0 {
            if angle - slope(x) >= step {
                upper.push(p(x, thick(x)));
                angle = slope(x);
            }
            x += (x * 1e-3).max(1e-8);
        }
        upper.push(p(1.0, thick(1.0)));
        upper.iter().rev().copied().chain(upper.iter().skip(1).map(|q| p(q.x, -q.y))).collect()
    }

    /// A point far off the outline is a mistake of the file, listed with
    /// its line as the others are and left out by its correction alone:
    /// one whose steps to the outline are longer than the whole outline is
    /// long without it. The points of this polyline, which crowd at its
    /// nose, are none of them far off; the other mistakes are judged by the
    /// outline without the far points (review finding 176).
    #[test]
    fn a_point_far_off_the_outline_is_a_mistake() {
        let far = |a: &ParsedAirfoil| a.cleanup.findings.iter().filter(|f| f.mistake == Mistake::FarOff).map(|f| (f.line, f.removes.clone())).collect::<Vec<_>>();
        let file = LoadFrame::default();
        // Every point of the polyline loads: its rear is not far off.
        let polyline = turning_polyline(0.12, 3.0, false);
        let a = parse(&text_of(&polyline, 6));
        assert_eq!((a.cleanup.findings.len(), a.coords.len()), (0, polyline.len()));
        assert_eq!(a.coords.iter().map(|q| q.x).fold(0.0, f64::max), 1.0);

        let good = naca0012_of(40);
        let n = good.len();
        let outline = parse(&text_of(&good, 6)).coords;
        // Prose after the outline, as mid321a-tf.dat ends: "400,000 and
        // more." reads as the point (400, 0), at line n + 3.
        let a = parse(&format!("{}electric models, for Re numbers from 60,000 up to\n400,000 and more.\n", text_of(&good, 6)));
        assert_eq!(far(&a), [(Some(n + 3), vec![n])]);
        assert_eq!(a.cleanup.findings.len(), 1);
        assert_eq!((&a.coords, a.precision), (&outline, 6));
        assert_eq!(a.as_read(file).0.len(), n + 1, "as read, it is kept");
        // A point count as the first row (naca1-uiuc.dat).
        let a = parse(&format!("NACA-1 COWL\n       84.        0.\n\n{}", &text_of(&good, 6)[2..]));
        assert_eq!(far(&a), [(Some(2), vec![0])]);
        assert_eq!(a.coords, outline);
        // An end of data in e-notation sets no decimals, left out or not.
        let a = parse(&format!("{}9.99E+02 9.99E+02\n", text_of(&good, 6)));
        assert_eq!(far(&a), [(Some(n + 2), vec![n])]);
        assert_eq!((&a.coords, a.precision), (&outline, 6));
        assert_eq!(a.as_read(file).1, 6, "nor as read, one among plain decimals");
        assert_eq!(a.with_corrections(&[false], file).0.len(), n + 1, "its box cleared, it is kept");
        // In the middle, written twice: one mistake, both lines left out.
        let mut twice = good.clone();
        twice.splice(20..20, [p(61.0, 61.0), p(61.0, 61.0)]);
        let a = parse(&text_of(&twice, 6));
        assert_eq!(far(&a), [(Some(22), vec![20, 21])]);
        assert_eq!(a.coords, outline);
        // Two at once, at the start and at the end.
        let mut both = vec![p(84.0, 0.0)];
        both.extend(&good);
        both.push(p(400.0, 0.0));
        let a = parse(&text_of(&both, 6));
        assert_eq!(far(&a), [(Some(2), vec![0]), (Some(n + 3), vec![n + 1])]);
        assert_eq!(a.coords, outline);
        // A point that sticks out of the outline by a twentieth of the
        // chord is a spike, also with a point 400 chords off.
        let mut spiked = good.clone();
        spiked[20].y += 0.05;
        spiked.push(p(400.0, 0.0));
        let a = parse(&text_of(&spiked, 6));
        let kinds: Vec<(Mistake, usize)> = a.cleanup.findings.iter().map(|f| (f.mistake, f.index)).collect();
        assert_eq!(kinds, [(Mistake::Spike, 20), (Mistake::FarOff, n)]);
        assert_eq!(a.coords.len(), n - 1);
    }

    /// Far points that keep the outline long for one another are found
    /// together, and a run of them holds only points off the outline: marks
    /// after the upper and after the lower side leave the lower side, marks
    /// at both ends of a closed outline are both listed (and a spike in it is
    /// still found), and two far points at the ends, one in front and one
    /// behind, are found around a blunt trailing edge too. A point count
    /// before an open line leaves it at a corner. Marks in front of
    /// the nose, after the upper and after the lower side, are found, and
    /// marks of 999 around an outline in percent of its chord, and two rows
    /// before the sides of an outline listed each from the nose (review
    /// finding 176).
    #[test]
    fn far_points_that_keep_the_outline_long_are_found_together() {
        let far = |a: &ParsedAirfoil| a.cleanup.findings.iter().filter(|f| f.mistake == Mistake::FarOff).map(|f| (f.line, f.removes.clone())).collect::<Vec<_>>();
        let good = naca0012_of(30);
        let outline = parse(&text_of(&good, 6)).coords;
        // 31 points from the upper trailing edge to the nose, a mark, 16
        // points of a lower side, a mark.
        let mark = p(999.0, 999.0);
        let lower = naca0012_of(16)[17..].to_vec();
        let mut marked = good[..31].to_vec();
        marked.push(mark);
        marked.extend(&lower);
        marked.push(mark);
        let a = parse(&text_of(&marked, 6));
        assert_eq!(far(&a), [(Some(33), vec![31]), (Some(50), vec![48])]);
        assert_eq!(a.coords.len(), 47);
        // A mark before and after a NACA 0012 of 61 points.
        let mut framed = vec![mark];
        framed.extend(&good);
        framed.push(mark);
        let a = parse(&text_of(&framed, 6));
        assert_eq!(far(&a), [(Some(2), vec![0]), (Some(64), vec![62])]);
        assert_eq!(a.coords, outline);
        framed[21].y += 0.05;
        let a = parse(&text_of(&framed, 6));
        let kinds: Vec<(Mistake, usize)> = a.cleanup.findings.iter().map(|f| (f.mistake, f.index)).collect();
        assert_eq!(kinds, [(Mistake::FarOff, 0), (Mistake::Spike, 21), (Mistake::FarOff, 62)]);
        assert_eq!(a.coords.len(), 60);
        // One in front of the nose and one behind a blunt trailing edge.
        let mut blunt = good.clone();
        (blunt[0].y, blunt[60].y) = (0.0013, -0.0013);
        let mut both = vec![p(-84.0, 0.0)];
        both.extend(&blunt);
        both.push(p(400.0, 0.0));
        let a = parse(&text_of(&both, 6));
        assert_eq!(far(&a), [(Some(2), vec![0]), (Some(64), vec![62])]);
        assert_eq!(a.coords, parse(&text_of(&blunt, 6)).coords);
        // The same mark after the upper side and after the lower side, in
        // front of the nose.
        let mut front = good.clone();
        front.insert(30, p(-84.0, 0.0));
        front.push(p(-84.0, 0.0));
        let a = parse(&text_of(&front, 6));
        assert_eq!(far(&a), [(Some(32), vec![30]), (Some(64), vec![62])]);
        assert_eq!(a.coords, outline);
        // Marks around an outline in percent of its chord.
        let mut percent: Vec<Vec2> = good.iter().map(|q| q * 100.0).collect();
        percent.insert(0, p(999.0, 0.0));
        percent.push(p(999.0, 0.0));
        let a = parse(&text_of(&percent, 6));
        assert_eq!(far(&a), [(Some(2), vec![0]), (Some(64), vec![62])]);
        assert_eq!(a.coords.len(), good.len());
        // Two rows of numbers before both sides, each from the nose.
        let mut sides = vec![p(12.0, 9.0), p(8.0, 11.0)];
        sides.extend(good[..31].iter().rev().chain(&good[30..]));
        let a = parse(&text_of(&sides, 6));
        assert_eq!(far(&a), [(Some(2), vec![0, 1])]);
        assert_eq!(a.coords.len(), good.len() + 1);
        // A mark after an outline whose first row is a stray point too near
        // to be far off.
        let mut stray = vec![p(0.3, 1.8)];
        stray.extend(&good);
        stray.push(mark);
        assert_eq!(far(&parse(&text_of(&stray, 6))), [(Some(64), vec![62])]);
        // The point count before an open cowl from (0, 0) to (1, 1), as
        // naca1-uiuc.dat has it.
        let cowl: Vec<Vec2> = (0..=40).map(|i| std::f64::consts::FRAC_PI_2 * i as f64 / 40.0).map(|t| p(1.0 - t.cos(), t.sin())).collect();
        let a = parse(&format!("NACA-1 COWL\n       84.        0.\n\n{}", &text_of(&cowl, 6)[2..]));
        assert_eq!(far(&a), [(Some(2), vec![0])]);
        assert_eq!(a.coords, parse(&text_of(&cowl, 6)).coords);
    }

    /// No point of these coarse shapes is far off: the nose of a wedge
    /// whose blunt base is closed through its middle, of a diamond thickest
    /// behind its middle, of an open wedge with a straight lower side; the
    /// end of a closed outline; the trailing edge of outlines whose points
    /// crowd at the nose, the rear one step a side, about a pointed or a
    /// round nose; and the ends of open lines that crowd at one end, a flat
    /// plate either way round and a cambered line. Nor is the trailing edge
    /// of these closed outlines written once, at the start or at the end of
    /// the list, their rear a few long steps: polylines of NACA 0006 to 0018
    /// that turn by 5 to 45 degrees a step, sharp and blunt, a kite whose
    /// blunt front turns sharply, a cambered outline whose lower side is
    /// hollow, one whose flat lower side is one step from the nose. Nor is the
    /// trailing edge, written at both ends or once, of an outline with a
    /// hollow lower side whose rear is one long step a side. Nor are more
    /// than a fifth of the places: the two at the nose of an outline of five
    /// points, the trailing edge after three points about a nose (review
    /// finding 176).
    #[test]
    fn no_point_of_these_coarse_shapes_is_far_off() {
        let round: Vec<Vec2> = (0..=4).map(|i| std::f64::consts::FRAC_PI_2 * (1.0 + 0.5 * i as f64)).map(|t| p(0.05 + 0.05 * t.cos(), 0.05 * t.sin())).collect();
        let mut shapes = vec![
            vec![p(1.0, 0.0), p(1.0, 0.05), p(0.0, 0.0), p(1.0, -0.05), p(1.0, 0.0)],
            vec![p(1.0, 0.0), p(0.6, 0.05), p(0.0, 0.0), p(0.6, -0.05), p(1.0, 0.0)],
            vec![p(1.0, 0.05), p(0.5, 0.025), p(0.0, 0.0), p(1.0, -0.08)],
            vec![p(1.0, 0.005), p(0.3, 0.06), p(0.0, 0.0), p(0.3, -0.06), p(1.0, -0.005)],
            vec![p(1.0, 0.0), p(0.1, 0.01), p(0.05, 0.01), p(0.0, 0.0), p(0.05, -0.01), p(0.1, -0.01), p(1.0, 0.0)],
            std::iter::once(p(1.0, 0.0)).chain(round).chain([p(1.0, 0.0)]).collect(),
            vec![p(1.0, 0.0), p(0.1, 0.0), p(0.05, 0.0), p(0.0, 0.0)],
            vec![p(0.0, 0.0), p(0.05, 0.0), p(0.1, 0.0), p(1.0, 0.0)],
            vec![p(1.0, 0.0), p(0.3, 0.04), p(0.1, 0.03), p(0.05, 0.02), p(0.02, 0.01), p(0.0, 0.0)],
            // The trailing edge written once.
            vec![p(1.0, 0.0), p(0.3, 0.06), p(0.1, 0.045), p(0.02, 0.02), p(0.0, 0.0), p(0.02, -0.02), p(0.1, -0.045), p(0.3, -0.06)],
            vec![p(0.3, 0.06), p(0.1, 0.045), p(0.02, 0.02), p(0.0, 0.0), p(0.02, -0.02), p(0.1, -0.045), p(0.3, -0.06), p(1.0, 0.0)],
            vec![p(1.0, 0.005), p(0.3, 0.06), p(0.0, 0.0), p(0.3, -0.06)],
            vec![p(1.0, 0.0), p(0.02, 0.05), p(0.0, 0.0), p(0.02, -0.05)],
            vec![p(1.0, 0.0), p(0.2, 0.0712), p(0.1, 0.0438), p(0.0, 0.0), p(0.1, 0.0138), p(0.2, 0.0312)],
            vec![p(0.2, 0.0712), p(0.1, 0.0438), p(0.0, 0.0), p(0.1, 0.0138), p(0.2, 0.0312), p(1.0, 0.0)],
            vec![p(0.3, 0.07), p(0.15, 0.065), p(0.08, 0.05), p(0.04, 0.035), p(0.015, 0.02), p(0.004, 0.01), p(0.0, 0.0), p(1.0, 0.0)],
        ];
        // Every eighth point of cap21c-uiuc.dat, and the points of M7-nasg.dat,
        // one for each 30 degrees of turn, the trailing edge at the end only.
        shapes.push(vec![p(1.0, 0.0), p(0.989074, 0.001237), p(0.0633, 0.06695), p(0.0633, -0.05935), p(0.979410, -0.001891)]);
        shapes.push(vec![p(0.018245, 0.024007), p(0.005191, 0.012375), p(0.0, 0.0), p(1.0, 0.0)]);
        // The points of e379-uiuc.dat, one for each 10 degrees of turn.
        let hollow = [
            (1.0, 0.0), (0.2377, 0.0833), (0.1056, 0.0602), (0.0392, 0.0352), (0.0129, 0.0183), (0.0053, 0.0106),
            (0.0012, 0.0040), (0.0001, -0.0007), (0.0028, -0.0011), (0.1647, 0.0563), (0.3417, 0.0741), (1.0, 0.0),
        ]
        .map(|(x, y)| p(x, y));
        shapes.extend([hollow.to_vec(), hollow[..11].to_vec(), hollow[1..].to_vec()]);
        for thickness in [0.06, 0.09, 0.12, 0.15, 0.18] {
            for step in (1..=9).map(|k| 5.0 * k as f64) {
                for blunt in [false, true] {
                    let outline = turning_polyline(thickness, step, blunt);
                    let n = outline.len();
                    shapes.push(outline[..n - 1].to_vec());
                    shapes.push(outline[1..].to_vec());
                }
            }
        }
        for shape in shapes {
            assert_eq!(clean_outline(shape.clone()), (shape.clone(), Cleanup::default()), "{shape:?}");
        }
    }

    /// A Lednicer header whose counts add up to the points but split them
    /// where the list runs on does not say where the lower surface begins:
    /// the step back to the nose does, with a blank line there or without
    /// (e850-uiuc: 33 and 35 points said, 35 and 33 written). A header that
    /// splits them at a step back is taken, also where a mistyped point
    /// makes a longer one.
    #[test]
    fn a_lednicer_header_with_wrong_counts_does_not_split_the_surfaces() {
        let good = naca0012_of(34);
        let file = |upper: usize, lower: usize, between: &str, edit: &dyn Fn(&mut Vec<Vec2>)| {
            let mut rows: Vec<Vec2> = good[..=34].iter().rev().chain(&good[34..]).copied().collect();
            edit(&mut rows);
            let lines: Vec<String> = rows.iter().map(|q| format!("{:.6} {:.6}\n", q.x, q.y)).collect();
            format!("t\n{upper} {lower}\n\n{}{between}{}", lines[..35].concat(), lines[35..].concat())
        };
        let right = parse(&file(35, 35, "\n", &|_| ()));
        assert_eq!(right.coords.len(), 69);
        assert!(right.coords.iter().zip(&good).all(|(a, b)| (a - b).norm() < 1e-5) && !right.cleanup.any());
        for (upper, lower) in [(33, 37), (34, 36), (36, 34), (37, 33)] {
            for between in ["\n", ""] {
                let a = parse(&file(upper, lower, between, &|_| ()));
                assert_eq!((&a.coords, a.cleanup.any()), (&right.coords, false), "{upper} {lower} {between:?}");
            }
        }
        // An x near the tail mistyped as 9.9: a longer step back than the one to the nose.
        let mistyped = parse(&file(35, 35, "\n", &|rows| rows[30].x = 9.9));
        assert_eq!(mistyped.read_points.len(), 69);
        assert_eq!(mistyped.read_points.iter().position(|q| q.x == 9.9), Some(4));
    }

    /// A mark far off the outline does not widen the box a first row that
    /// reads as numbers is judged by: `0012 64` stays the name, also where
    /// its numbers add up to the points as a Lednicer header's would
    /// (review finding 818).
    #[test]
    fn an_end_mark_leaves_a_name_of_numbers_the_name() {
        for n in [15, 37] {
            let outline = text_of(&naca0012_of(n), 5);
            let points = outline.split_once('\n').unwrap().1;
            for mark in ["", "999 999\n", "9.99E+02 9.99E+02\n"] {
                let a = parse(&format!("0012 64\n{points}{mark}"));
                assert_eq!(a.name.as_deref(), Some("0012 64"), "{n} {mark:?}");
                assert_eq!(a.coords, parse(&outline).coords, "{n} {mark:?}");
                assert_eq!(a.read_points.len(), 2 * n + 1 + usize::from(!mark.is_empty()), "{n} {mark:?}");
            }
        }
    }

    /// A name is one line without tabs, whatever the text it is read from
    /// holds: the head row "x, tab, y" of a spreadsheet, a file's name, a
    /// name that reads as numbers.
    #[test]
    fn a_name_is_read_without_control_characters() {
        let points = "1 0\n0.5 0.06\n0 0\n0.5 -0.06\n1 0\n";
        let name = |text: &str, file: Option<&str>| parse_airfoil_text(&format!("{text}{points}"), file).unwrap().name;
        assert_eq!(name("x\ty\n", None).as_deref(), Some("x y"));
        assert_eq!(name("0012\t64\n", None).as_deref(), Some("0012 64"));
        assert_eq!(name("", Some("wing\t\u{b}2\u{2028}\u{2029}a")).as_deref(), Some("wing 2 a"));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.spline.dat");
        std::fs::write(&path, "x\ty\n# degree 3\n1 0\n0.5 0.06\n0 0\n0.5 -0.06\n").unwrap();
        assert_eq!(parse_spline_data(&path).unwrap().name, "x y");
    }

    #[test]
    fn name_lines_round_trip() {
        assert_eq!(name_line("#name"), "\\#name");
        assert_eq!(name_line("\\#x"), "\\\\#x");
        assert_eq!(name_of_line("\\\\#x"), "\\#x");
        assert_eq!(name_of_line("plain"), "plain");
    }

    /// A name that would be read as a point, or as a comment, is a name
    /// still where a file written with it is read again, at any chord: a
    /// point of (63, -415) is no stray one beside a chord of 1000 (review
    /// finding 208).
    #[test]
    fn a_name_that_reads_as_a_point_is_read_back_as_the_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.spline.dat");
        for chord in [1.0, 1000.0] {
            let points: Vec<Vec2> = naca0012().iter().map(|q| q * chord).collect();
            for name in ["63-415", "0012 64", "0012 64 #2", "\\63-415", "\\\\0012 64", "61 61", "(1,5; 2)", "#63 415", "NACA 0012", "\\plain"] {
                let read = parse(&airfoil_data_text(&points, Some(name), Some(8)).unwrap());
                assert_eq!((read.name.as_deref(), read.read_points.len(), read.cleanup.any()), (Some(name), points.len(), false), "chord {chord}");
                let spline = SplineFile {
                    name: name.into(),
                    degree: Some(3),
                    control_points: vec![vec![p(chord, 0.0), p(0.0, 0.1), p(0.0, -0.1), p(chord, 0.0)]],
                    knots: Some(vec![open_uniform_knots(3, 4).unwrap()]),
                    continuity: None,
                };
                export_spline_data(&path, &spline, Some(6)).unwrap();
                assert_eq!(parse_spline_data(&path).unwrap(), spline);
            }
        }
    }

    /// UTF-16 without a byte order mark is told by the zero bytes on one
    /// side of its pairs; zero bytes elsewhere, a name padded with them, are
    /// left out of a text that is read as any other (review finding 220).
    #[test]
    fn zero_bytes_that_pad_a_text_do_not_make_it_utf_16() {
        let text = "NACA 0012 é\n1.0 0.0\n0.5 0.06\n0.0 0.0\n0.5 -0.06\n1.0 0.0\n";
        let utf_16: Vec<u16> = text.encode_utf16().collect();
        assert_eq!(decode(&utf_16.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>()), text);
        assert_eq!(decode(&utf_16.iter().flat_map(|c| c.to_be_bytes()).collect::<Vec<u8>>()), text);
        for padding in [1, 2, 7, 101, 200] {
            let padded = text.replacen('\n', &format!("{}\n", "\0".repeat(padding)), 1);
            assert_eq!(decode(padded.as_bytes()), text, "{padding} zero bytes");
            let latin: Vec<u8> = padded.chars().map(|c| c as u8).collect();
            assert_eq!(decode(&latin), text, "{padding} zero bytes, Windows-1252");
        }
    }

    #[test]
    fn spline_file_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.deg5.spline.dat");
        let knots = vec![bspline_varpro::clamped_knots(3, &[0.3]), open_uniform_knots(3, 4).unwrap()];
        let spline = SplineFile {
            name: "0012 64".into(),
            degree: Some(3),
            control_points: vec![
                vec![p(1.0, 0.0), p(0.7, 0.1), p(0.3, 0.1), p(0.1, 0.05), p(0.0, 0.0)],
                vec![p(0.0, 0.0), p(0.3, -0.1), p(0.7, -0.1), p(1.0, 0.0)],
            ],
            knots: Some(knots),
            continuity: Some(vec!["G2".into()]),
        };
        export_spline_data(&path, &spline, Some(6)).unwrap();
        assert_eq!(parse_spline_data(&path).unwrap(), spline);
    }
}
