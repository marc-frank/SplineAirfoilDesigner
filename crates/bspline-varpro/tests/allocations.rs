//! What an evaluation of a curve allocates. The shape of an airfoil takes
//! some 16,000 evaluations and a library's chords millions, so an
//! allocation more in each is most of their time.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use bspline_varpro::{BSpline, Vec2};

/// The system's allocator, counting the allocations of each thread.
struct Counting;

thread_local! {
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT.try_with(|c| c.set(c.get() + 1));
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
