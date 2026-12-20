use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use pappaya_check::check;
use pappaya_interp::{MemoryHost, Stopped, run_main_limited};
use pappaya_syntax::parse;

struct Counting;

thread_local! {
    static ALLOCATED: Cell<usize> = const { Cell::new(0) };
}

fn count(size: usize) {
    ALLOCATED.with(|total| total.set(total.get().saturating_add(size)));
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count(new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

const SIXTY_FOUR_MIB: usize = 64 << 20;

#[test]
fn a_join_too_large_for_the_budget_stops_before_it_is_built() {
    let src = "function main() -> Int { var s = \"x\"; var i = 0; while i < 16 { s = s + s; i = i + 1; } let parts = split(s, \"\"); let big = join(parts, s); return len(big); }";
    let program = check(&parse(src).expect("parses")).expect("checks");
    let before = ALLOCATED.with(Cell::get);
    let outcome = run_main_limited(&program, &mut MemoryHost::default(), 100_000);
    let allocated = ALLOCATED.with(Cell::get) - before;
    assert_eq!(outcome, Err(Stopped::OutOfSteps));
    assert!(
        allocated < SIXTY_FOUR_MIB,
        "the run allocated {allocated} bytes; the join it was refused would hold about 4 GiB"
    );
}
