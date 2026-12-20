use pappaya_rt::List;
use std::cell::Cell;
use std::rc::Rc;

struct Counted(Rc<Cell<u32>>);

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

fn counters(count: usize) -> Vec<Rc<Cell<u32>>> {
    (0..count).map(|_| Rc::new(Cell::new(0))).collect()
}

fn list_of(counters: &[Rc<Cell<u32>>]) -> List<Counted> {
    counters
        .iter()
        .map(|counter| Counted(Rc::clone(counter)))
        .collect()
}

fn drops(counters: &[Rc<Cell<u32>>]) -> Vec<u32> {
    counters.iter().map(|counter| counter.get()).collect()
}

#[test]
fn dropping_a_list_drops_each_item_exactly_once() {
    let counters = counters(5);
    let list = list_of(&counters);
    assert_eq!(drops(&counters), [0; 5]);
    drop(list);
    assert_eq!(drops(&counters), [1; 5]);
}

#[test]
fn an_owning_iteration_dropped_part_way_drops_each_item_exactly_once() {
    let counters = counters(5);
    let mut items = list_of(&counters).into_iter();
    drop(items.next());
    drop(items.next());
    assert_eq!(drops(&counters), [1, 1, 0, 0, 0]);
    drop(items);
    assert_eq!(drops(&counters), [1; 5]);
}
