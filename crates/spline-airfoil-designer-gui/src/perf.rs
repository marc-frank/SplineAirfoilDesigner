//! Named spans of the UI thread's work, summed per frame, for the frame
//! time harness (`perf_tests`). Outside the tests a span is nothing: the
//! app built for use measures nothing and keeps nothing. For the tests it
//! counts what a thread allocates too, which unlike its time is the same on
//! a busy computer ([`allocations`]).

#[cfg(test)]
thread_local! {
    static SPANS: std::cell::RefCell<Vec<(&'static str, f64)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Times from its making to its drop under its name (in the tests).
#[cfg(test)]
pub struct Span {
    name: &'static str,
    start: web_time::Instant,
}

/// Nothing: spans are measured in the tests only.
#[cfg(not(test))]
pub struct Span;

#[cfg(test)]
pub fn span(name: &'static str) -> Span {
    Span { name, start: web_time::Instant::now() }
}

#[cfg(not(test))]
#[inline(always)]
pub fn span(_name: &'static str) -> Span {
    Span
}

/// Ends nothing (so a span can be ended early with `drop` alike).
#[cfg(not(test))]
impl Drop for Span {
    #[inline(always)]
    fn drop(&mut self) {}
}

#[cfg(test)]
impl Drop for Span {
    fn drop(&mut self) {
        let ms = self.start.elapsed().as_secs_f64() * 1000.0;
        SPANS.with(|s| s.borrow_mut().push((self.name, ms)));
    }
}

/// How many spans of `name` ended since the last take.
#[cfg(test)]
pub fn count(name: &str) -> usize {
    SPANS.with(|s| s.borrow().iter().filter(|(n, _)| *n == name).count())
}

/// The spans since the last take, summed by name, in the order they first
/// ended.
#[cfg(test)]
pub fn take() -> Vec<(&'static str, f64)> {
    let spans = SPANS.with(|s| std::mem::take(&mut *s.borrow_mut()));
    let mut summed: Vec<(&'static str, f64)> = Vec::new();
    for (name, ms) in spans {
        match summed.iter_mut().find(|(n, _)| *n == name) {
            Some(e) => e.1 += ms,
            None => summed.push((name, ms)),
        }
    }
    summed
}

/// The system's allocator, counting the allocations of each thread.
#[cfg(test)]
struct Counting;

#[cfg(test)]
thread_local! {
    static ALLOCATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn count_allocation() {
    // Not while the thread ends.
    let _ = ALLOCATIONS.try_with(|n| n.set(n.get() + 1));
}

#[cfg(test)]
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        count_allocation();
        std::alloc::System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        count_allocation();
        std::alloc::System.alloc_zeroed(layout)
    }

    unsafe fn realloc(&self, at: *mut u8, layout: std::alloc::Layout, size: usize) -> *mut u8 {
        count_allocation();
        std::alloc::System.realloc(at, layout, size)
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: std::alloc::Layout) {
        std::alloc::System.dealloc(at, layout)
    }
}

#[cfg(test)]
#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// How many allocations `work` makes on this thread.
#[cfg(test)]
pub fn allocations(work: impl FnOnce()) -> usize {
    let before = ALLOCATIONS.get();
    work();
    ALLOCATIONS.get() - before
}
