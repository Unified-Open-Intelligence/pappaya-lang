#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    It,
    Constant,
    Option,
    Adjective,
    Phrase,
    Local,
    Procedure,
    Arguments,
    Input,
    FileContents,
    Writing,
    Renaming,
}

pub fn not_in_an_adjective(used: Use) -> Option<&'static str> {
    #[cfg(test)]
    if let Some(changed) = mutant::changed(used) {
        return changed;
    }
    match used {
        Use::It | Use::Constant | Use::Option | Use::Adjective | Use::Phrase => None,
        Use::Local => Some("a local"),
        Use::Procedure => Some("a procedure's result"),
        Use::Arguments => Some("the arguments"),
        Use::Input => Some("the input"),
        Use::FileContents => Some("a file's contents"),
        Use::Writing => Some("an outcome of writing"),
        Use::Renaming => Some("an outcome of renaming"),
    }
}

#[cfg(test)]
pub mod mutant {
    use std::cell::Cell;

    use super::Use;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Change {
        Allow(Use),
        Deny(Use),
    }

    thread_local! {
        static CHANGE: Cell<Option<Change>> = const { Cell::new(None) };
    }

    struct Restore(Option<Change>);

    impl Drop for Restore {
        fn drop(&mut self) {
            CHANGE.set(self.0);
        }
    }

    pub fn with_the_rule_changed<T>(change: Change, run: impl FnOnce() -> T) -> T {
        let _restore = Restore(CHANGE.replace(Some(change)));
        run()
    }

    pub fn changed(used: Use) -> Option<Option<&'static str>> {
        match CHANGE.get()? {
            Change::Allow(allowed) if allowed == used => Some(None),
            Change::Deny(denied) if denied == used => Some(Some("a use the changed rule denies")),
            Change::Allow(_) | Change::Deny(_) => None,
        }
    }
}
