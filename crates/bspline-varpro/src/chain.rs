//! The data of a chain as one ordered point sequence.
//!
//! The chain is fitted to all points as a whole. Every point has a chain
//! parameter `u` in `[0, S]`; a point of section `s` lies in `[s, s + 1]`
//! at local parameter `u - s`. A point shared by consecutive sections
//! (their junction) is one data point at the integer between them: the end
//! of the one and the start of the other.

use std::ops::Range;

use crate::basis::{centripetal_parameters, CENTRIPETAL};
use crate::curve::BSpline;
use crate::reparam::Blocks;
use crate::{Error, Result, Vec2};

/// Whether each section after the first starts at the last point of the one
/// before ([`one_point`]).
pub fn shared_junctions(sections: &[Vec<Vec2>]) -> Vec<bool> {
    let extent = largest_extent(sections.iter().flatten());
    sections.windows(2).map(|w| one_point(w[0][w[0].len() - 1], w[1][0], extent)).collect()
}

/// The indices in the chain's data ([`chain_data`]) of the points of each
/// section: a point two sections share (their junction) is in both.
pub fn section_points(sections: &[Vec<Vec2>]) -> Vec<Range<usize>> {
    let shared = shared_junctions(sections);
    let mut first = 0;
    let points = sections.iter().enumerate().map(|(s, section)| {
        let points = first..first + section.len();
        first = points.end - usize::from(shared.get(s) == Some(&true));
        points
    });
    points.collect()
}

/// Whether two points of data of this extent ([`largest_extent`]) are one
/// point: equal within rounding, 1e-12 of the extent on each axis.
pub fn one_point(a: Vec2, b: Vec2, extent: f64) -> bool {
    let d = a - b;
    d.x.abs().max(d.y.abs()) <= 1e-12 * extent.max(1e-300)
}

/// The largest per-axis range of a point set.
pub fn largest_extent<'a>(points: impl IntoIterator<Item = &'a Vec2>) -> f64 {
    let mut lo = Vec2::repeat(f64::INFINITY);
    let mut hi = Vec2::repeat(f64::NEG_INFINITY);
    for p in points {
        lo = lo.inf(p);
        hi = hi.sup(p);
    }
    let range = hi - lo;
    if range.x.is_finite() {
        range.x.max(range.y)
    } else {
        0.0
    }
}

/// All points in order, a shared junction point once.
pub fn chain_data(sections: &[Vec<Vec2>]) -> Vec<Vec2> {
    let mut data = Vec::new();
    for (section, points) in sections.iter().zip(section_points(sections)) {
        data.extend_from_slice(&section[data.len() - points.start..]);
    }
    data
}

/// Chain parameters from local parameters in `[0, 1]` per section.
///
/// A shared junction point is one point at the integer. Where sections do
/// not share it, no point is on the junction: the ending section's last
/// point starts halfway along its last step and the next section's first
/// point halfway along its first, each on its own section. (Two points at
/// one parameter could never move apart, and one of them on the integer
/// would lie on the other section.)
pub fn chain_parameters(local: &[Vec<f64>], sections: &[Vec<Vec2>]) -> Vec<f64> {
    let shared = shared_junctions(sections);
    let mut u = Vec::new();
    for (s, t) in local.iter().enumerate() {
        let mut t = t.clone();
        let n = t.len();
        let (off_start, off_end) = (s > 0 && !shared[s - 1] && n > 1, s + 1 < local.len() && !shared[s] && n > 1);
        if off_start && off_end && n == 2 {
            // Both points of a two-point section move: halfway along their
            // step each would put them on one parameter, so each goes
            // halfway to the middle instead.
            t = vec![0.25, 0.75];
        } else {
            // Both from the given values, so the rule is the same from
            // either end.
            let (first, last) = (0.5 * t[1.min(n - 1)], 0.5 * (t[n.saturating_sub(2)] + 1.0));
            if off_start {
                t[0] = first;
            }
            if off_end {
                t[n - 1] = last;
            }
        }
        if s > 0 && shared[s - 1] {
            t.remove(0);
        }
        u.extend(t.iter().map(|v| v + s as f64));
    }
    u
}

/// Centripetal chain parameters of the sections.
pub fn initial_chain_parameters(sections: &[Vec<Vec2>]) -> Vec<f64> {
    let local: Vec<Vec<f64>> = sections.iter().map(|s| centripetal_parameters(s, CENTRIPETAL)).collect();
    chain_parameters(&local, sections)
}

/// Chain parameters a caller gives: one nondecreasing value per data point
/// from 0 to `S`, each point of section `s` between `s` and `s + 1` and a
/// shared junction point at its integer, or one array from 0 to 1 per
/// section.
#[derive(Debug, Clone, PartialEq)]
pub enum Parameters {
    Chain(Vec<f64>),
    Sections(Vec<Vec<f64>>),
}

fn isclose(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-8 + 1e-5 * b.abs()
}

fn increasing_from_to(t: &[f64], first: f64, last: f64) -> bool {
    !t.is_empty()
        && t.iter().all(|v| v.is_finite())
        && t.windows(2).all(|w| w[1] >= w[0])
        && isclose(t[0], first)
        && isclose(t[t.len() - 1], last)
}

/// Checks caller-given parameters and converts them to chain parameters.
pub fn validate_chain_parameters(parameters: &Parameters, sections: &[Vec<Vec2>]) -> Result<Vec<f64>> {
    let num_points = chain_data(sections).len();
    let count = sections.len() as f64;
    let blocks = Blocks::new(sections);
    let u = match parameters {
        Parameters::Chain(u) => {
            // A point's parameter stays in its section, and a junction
            // point's is its integer: the fit's unknowns hold no other.
            if u.len() != num_points || !increasing_from_to(u, 0.0, count) || !blocks.holds(u, isclose) {
                return Err(Error::ChainParameters);
            }
            u.clone()
        }
        Parameters::Sections(local) => {
            let valid = local.len() == sections.len()
                && local.iter().zip(sections).all(|(t, s)| t.len() == s.len() && increasing_from_to(t, 0.0, 1.0));
            if !valid {
                return Err(Error::SectionParameters);
            }
            chain_parameters(local, sections)
        }
    };
    // As the fit holds them: ends on their integers, gaps no narrower than
    // the unknowns allow.
    Ok(blocks.parameters(&blocks.eta(&u)))
}

/// Section and local parameter of a chain parameter. A junction point is
/// on both sections; it is placed on the one starting there, which gives
/// the same point (the junction joins them).
pub fn locate(u: f64, num_sections: usize) -> (usize, f64) {
    let u = u.clamp(0.0, num_sections as f64);
    let section = (u.floor() as usize).min(num_sections - 1);
    (section, u - section as f64)
}

/// Point indices and local parameters of the points on each section. A
/// point on a junction (an integer `u`) is on both sections: at the end of
/// the one and the start of the other.
pub fn groups(u: &[f64], num_sections: usize) -> Vec<(Vec<usize>, Vec<f64>)> {
    let mut groups = vec![(Vec::new(), Vec::new()); num_sections];
    for (i, &value) in u.iter().enumerate() {
        let (s, local) = locate(value, num_sections);
        if local == 0.0 && s > 0 {
            groups[s - 1].0.push(i);
            groups[s - 1].1.push(1.0);
        }
        groups[s].0.push(i);
        groups[s].1.push(local);
    }
    groups
}

/// The chain point at a chain parameter.
pub fn evaluate_chain(curves: &[BSpline], u: f64) -> Vec2 {
    let (s, local) = locate(u, curves.len());
    curves[s].point(local)
}

/// The squared distance of each point of a chain's `data` ([`chain_data`])
/// to its curve point, the one at its chain parameter.
pub fn squared_distances(data: &[Vec2], parameters: &[f64], curves: &[BSpline]) -> Vec<f64> {
    data.iter().zip(parameters).map(|(d, &u)| (evaluate_chain(curves, u) - d).norm_squared()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sections() -> Vec<Vec<Vec2>> {
        vec![
            vec![Vec2::new(1.0, 0.1), Vec2::new(0.5, 0.1), Vec2::new(0.0, 0.0)],
            vec![Vec2::new(0.0, 0.0), Vec2::new(0.5, -0.1), Vec2::new(1.0, -0.1)],
        ]
    }

    #[test]
    fn shared_junction_is_one_point() {
        let s = sections();
        assert_eq!(shared_junctions(&s), vec![true]);
        assert_eq!(chain_data(&s).len(), 5);
        assert_eq!(section_points(&s), [0..3, 2..5]);
        let u = initial_chain_parameters(&s);
        assert_eq!(u.len(), 5);
        assert_eq!((u[0], u[2], u[4]), (0.0, 1.0, 2.0));
    }

    /// Without a shared point no point is on the junction: the two end
    /// points sit half a step off it, each on its own section, the same
    /// from either end.
    #[test]
    fn sections_that_share_no_point_have_none_on_the_junction() {
        let mut s = sections();
        s[1][0] = Vec2::new(0.05, -0.02);
        let u = initial_chain_parameters(&s);
        let local: Vec<Vec<f64>> = s.iter().map(|p| centripetal_parameters(p, 0.5)).collect();
        assert_eq!(u.len(), 6);
        assert_eq!(section_points(&s), [0..3, 3..6]);
        assert_eq!(u[2], 0.5 * (local[0][1] + 1.0));
        assert_eq!(u[3], 1.0 + 0.5 * local[1][1]);
        // A middle section of two points that shares neither end.
        let mut three = s.clone();
        three[1].remove(1);
        three.push(vec![Vec2::new(1.1, -0.1), Vec2::new(1.2, 0.0)]);
        assert_eq!(initial_chain_parameters(&three)[3..5], [1.25, 1.75]);
        for s in [s, three] {
            let u = initial_chain_parameters(&s);
            let reversed: Vec<Vec<Vec2>> = s.iter().rev().map(|p| p.iter().rev().copied().collect()).collect();
            let back = initial_chain_parameters(&reversed);
            let count = s.len() as f64;
            for (x, y) in u.iter().zip(back.iter().rev()) {
                assert!((x - (count - y)).abs() < 1e-15, "{u:?} {back:?}");
            }
        }
    }

    #[test]
    fn a_junction_point_is_in_both_groups() {
        let groups = groups(&[0.0, 0.5, 1.0, 1.5, 2.0], 2);
        assert_eq!(groups[0], (vec![0, 1, 2], vec![0.0, 0.5, 1.0]));
        assert_eq!(groups[1], (vec![2, 3, 4], vec![0.0, 0.5, 1.0]));
    }

    /// Given chain parameters keep each point in its section and a shared
    /// junction point on its integer.
    #[test]
    fn given_parameters_keep_their_sections() {
        let s = sections();
        let u = validate_chain_parameters(&Parameters::Chain(vec![0.0, 0.4, 1.0 + 1e-9, 1.6, 2.0]), &s).unwrap();
        assert_eq!(u[2], 1.0);
        assert!(validate_chain_parameters(&Parameters::Chain(vec![0.0, 0.4, 0.9, 1.6, 2.0]), &s).is_err());
        assert!(validate_chain_parameters(&Parameters::Chain(vec![0.0, 1.2, 1.3, 1.6, 2.0]), &s).is_err());
    }

    /// A point is measured at its parameter, on its own section and at a
    /// junction on either.
    #[test]
    fn squared_distances_are_to_the_curve_points() {
        let curves = BSpline::chain(1, &vec![vec![0.0, 0.0, 1.0, 1.0]; 2], &[vec![Vec2::new(1.0, 0.0), Vec2::zeros()], vec![Vec2::zeros(), Vec2::new(0.0, 2.0)]]);
        let data = [Vec2::new(1.0, 0.0), Vec2::new(0.5, 3.0), Vec2::new(0.0, -2.0), Vec2::new(1.0, 1.0)];
        assert_eq!(squared_distances(&data, &[0.0, 0.5, 1.0, 1.5], &curves), [0.0, 9.0, 4.0, 1.0]);
    }

    #[test]
    fn locate_ends() {
        assert_eq!(locate(2.0, 2), (1, 1.0));
        assert_eq!(locate(1.0, 2), (1, 0.0));
        assert_eq!(locate(-1.0, 2), (0, 0.0));
    }
}
