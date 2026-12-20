pub const SAID_AS_SAY: [&str; 2] = ["print", "show"];

pub const INCREASE: &str = "increase";

pub const INCREASE_BY: &str = "by";

pub const GREATER_THAN: [&str; 2] = ["greater", "than"];

#[cfg(test)]
thread_local! {
    static HELD_BACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub fn held_back<T>(run: impl FnOnce() -> T) -> T {
    struct Restored(bool);
    impl Drop for Restored {
        fn drop(&mut self) {
            HELD_BACK.set(self.0);
        }
    }
    let _restored = Restored(HELD_BACK.replace(true));
    run()
}

#[cfg(test)]
pub fn are_read() -> bool {
    !HELD_BACK.get()
}

#[cfg(not(test))]
pub fn are_read() -> bool {
    true
}
