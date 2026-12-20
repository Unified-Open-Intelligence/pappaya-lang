use std::cell::Cell;

thread_local! {
    static WORDED_AS_BEFORE: Cell<bool> = const { Cell::new(false) };
}

pub fn worded_as_before() -> bool {
    WORDED_AS_BEFORE.with(Cell::get)
}

pub fn as_before<T>(work: impl FnOnce() -> T) -> T {
    struct Restored(bool);
    impl Drop for Restored {
        fn drop(&mut self) {
            WORDED_AS_BEFORE.with(|worded| worded.set(self.0));
        }
    }
    let _restored = Restored(WORDED_AS_BEFORE.with(|worded| worded.replace(true)));
    work()
}
