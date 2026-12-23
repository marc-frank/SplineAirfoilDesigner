//! What an evaluation of a curve allocates, and how many evaluations the
//! measures take, counted by what they allocate: evaluating a curve with
//! its derivatives allocates the list it returns.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use bspline_varpro::airfoil::{thickness_and_camber, Naca4};
use bspline_varpro::diagnostics::project;
use bspline_varpro::mixing::mix;
use bspline_varpro::{clamped_knots, fit, BSpline, ChainOptions, FitOptions, Silent, Vec2};

/// The system's allocator, counting the allocations of each thread and
/// their bytes.
struct Counting;

thread_local! {
    static COUNT: Cell<usize> = const { Cell::new(0) };
    static BYTES: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT.try_with(|c| c.set(c.get() + 1));
        let _ = BYTES.try_with(|b| b.set(b.get() + layout.size()));
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        System.dealloc(at, layout)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn allocations<R>(f: impl FnOnce() -> R) -> usize {
    let before = COUNT.get();
    std::hint::black_box(f());
    COUNT.get() - before
}

/// NACA 2412 with `per_side` points a side, cut at the nose.
fn naca(per_side: usize) -> Vec<Vec<Vec2>> {
    let points = Naca4::new("2412", true).unwrap().points(per_side);
    vec![points[..per_side].to_vec(), points[per_side - 1..].to_vec()]
}

/// A point or one derivative of a curve allocates nothing, and the
/// derivatives up to an order only the list they are returned in, at the
/// degrees and orders an airfoil's curves are measured with.
#[test]
fn an_evaluation_allocates_only_what_it_returns() {
    for degree in 1..=7 {
        let points = (0..degree + 4).map(|i| Vec2::new(i as f64, (i * i) as f64)).collect();
        let curve = BSpline::uniform(degree, points).unwrap();
        for u in [0.0, 0.3, 0.5, 1.0] {
            assert_eq!(allocations(|| curve.point(u)), 0, "degree {degree}");
            assert_eq!(allocations(|| curve.derivative(u, 1)), 0, "degree {degree}");
            for order in 0..=3 {
                assert_eq!(allocations(|| curve.derivatives(u, order)), 1, "degree {degree}, order {order}");
                assert_eq!(allocations(|| curve.left_derivatives(u, order)), 1, "degree {degree}, order {order}");
            }
        }
    }
}

/// The shape is measured with some 1,300 evaluations. (It took 8,400, most
/// of them for a table of the arc length only to space 8,000 points.)
#[test]
fn the_shape_takes_few_evaluations() {
    let curves = fit(&naca(81), &[10, 10], 5, &FitOptions::default(), &mut Silent).unwrap().curves();
    let taken = allocations(|| thickness_and_camber(&curves).unwrap());
    assert!(taken < 3000, "{taken}");
}

/// The search for the nearest point of a curve ends where its Newton step
/// no longer moves it: some three evaluations a point. (It then went on to
/// the middle of its bracket and converged again: some five a point.)
#[test]
fn the_nearest_point_takes_few_evaluations() {
    let sections = naca(81);
    let curves = fit(&sections, &[10, 10], 5, &FitOptions::default(), &mut Silent).unwrap().curves();
    for (points, curve) in sections.iter().zip(&curves) {
        let taken = allocations(|| project(points, curve)) - allocations(|| project(&[], curve));
        assert!(taken < 4 * points.len(), "{taken} for {} points", points.len());
    }
}

/// The derivatives in the knots keep one copy of the knots a knot, not one
/// a point: a point more allocates its row of each knot near it, the
/// `2 p` at most, and no more.
#[test]
fn a_point_of_a_free_knot_fit_copies_no_knots() {
    let taken = |per_side: usize| {
        let sections = naca(per_side);
        let knots = vec![clamped_knots(5, &[0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9]); 2];
        let problem = ChainOptions::default().problem(&sections, knots, 5).unwrap();
        let u = problem.initial_parameters();
        problem.residual(&u, &problem.theta);
        allocations(|| problem.knot_jacobian(&u, &problem.theta, &[true, true]))
    };
    let (few, many) = (taken(41), taken(141));
    assert!(many - few < 200 * 11, "{} for 200 points more", many - few);
}

/// Mixing twice the airfoils takes twice the memory. (The knots of all of
/// them were grouped again for each, which took four times.)
#[test]
fn a_mix_groups_its_knots_once() {
    let bytes = |count: usize| {
        let chains: Vec<Vec<BSpline>> = (0..count)
            .map(|i| {
                let points = (0..25).map(|j| Vec2::new(j as f64, (i * j) as f64)).collect();
                vec![BSpline::uniform(5, points).unwrap()]
            })
            .collect();
        let weights = vec![1.0 / count as f64; count];
        let before = BYTES.get();
        std::hint::black_box(mix(&chains, &weights).unwrap());
        BYTES.get() - before
    };
    let (some, twice) = (bytes(50), bytes(100));
    assert!(twice < 5 * some / 2, "{twice} bytes for 100, {some} for 50");
}
