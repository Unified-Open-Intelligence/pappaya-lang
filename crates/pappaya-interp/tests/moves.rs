use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use pappaya_check::check;
use pappaya_check::resolved::Program;
use pappaya_interp::{MemoryHost, Value, run_main};
use pappaya_syntax::parse;

struct Counting;

thread_local! {
    static ALLOCATED: Cell<usize> = const { Cell::new(0) };
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

fn count(size: usize) {
    ALLOCATED.with(|total| total.set(total.get().saturating_add(size)));
    ALLOCATIONS.with(|total| total.set(total.get().saturating_add(1)));
}

fn measured<T>(work: impl FnOnce() -> T) -> (T, usize, usize) {
    let (bytes, allocations) = (ALLOCATED.with(Cell::get), ALLOCATIONS.with(Cell::get));
    let result = work();
    let (bytes_after, allocations_after) = (ALLOCATED.with(Cell::get), ALLOCATIONS.with(Cell::get));
    assert!(
        bytes_after < usize::MAX && allocations_after < usize::MAX,
        "the allocation counters reached usize::MAX, so this measure cannot be trusted"
    );
    (result, bytes_after - bytes, allocations_after - allocations)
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

fn checked(src: &str) -> Program {
    check(&parse(src).expect("parses")).expect("checks")
}

fn value(src: &str) -> Value {
    run_main(&checked(src), &mut MemoryHost::default()).expect("runs")
}

fn bytes_to_run(src: &str) -> (Value, usize) {
    let program = checked(src);
    let (result, bytes, _) = measured(|| run_main(&program, &mut MemoryHost::default()));
    (result.expect("runs"), bytes)
}

fn pushes(how: &str, count: usize) -> String {
    format!(
        "function add(inout xs: List[Int], x: Int) {{ push(inout xs, x); }}\nfunction main() -> Int {{ var xs: List[Int] = []; var i = 0; while i < {count} {{ {how}(inout xs, i); i = i + 1; }} return len(xs); }}"
    )
}

#[test]
fn an_inout_list_is_moved_into_the_call_not_copied() {
    for how in ["push", "add"] {
        let (length, once) = bytes_to_run(&pushes(how, 1_000));
        assert_eq!(length, Value::Int(1_000), "`{how}`");
        let (length, twice) = bytes_to_run(&pushes(how, 2_000));
        assert_eq!(length, Value::Int(2_000), "`{how}`");
        assert!(
            twice * 2 < once * 5,
            "`{how}`: 1,000 calls allocated {once} bytes and 2,000 allocated {twice}; a copy on every call makes it about four times as much"
        );
    }
}

fn rows(declarations: &str, count: usize) -> String {
    format!(
        "{declarations}\nfunction main() -> List[Row] {{ var rows: List[Row] = []; var i = 0; while i < {count} {{ push(inout rows, Row {{ id: i, tag: Tag.Plain, next: None }}); i = i + 1; }} return rows; }}"
    )
}

#[test]
fn equal_lists_of_records_from_two_programs_compare_without_allocations_growing_with_the_rows() {
    let declarations =
        "struct Row { id: Int, tag: Tag, next: Option[Row] }\nenum Tag { Plain, Marked(Row) }";
    let shifted = "struct Pad { p: Int }\nenum Tag { Plain, Marked(Row) }\nstruct Row { id: Int, tag: Tag, next: Option[Row] }";
    let allocations_to_compare = |count| {
        let (left, right) = (
            value(&rows(declarations, count)),
            value(&rows(shifted, count)),
        );
        let (same, _, allocations) = measured(|| left == right);
        assert!(same, "{count} rows");
        allocations
    };
    let once = allocations_to_compare(1_000);
    let twice = allocations_to_compare(2_000);
    assert!(
        twice <= once + 16,
        "comparing 1,000 rows made {once} allocations and 2,000 made {twice}; proving the two types the same for every row makes it grow with the rows"
    );
}
