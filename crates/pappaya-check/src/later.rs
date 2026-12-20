use std::borrow::Cow;

use pappaya_syntax::ast::Program;

use crate::builtins::Callable;

#[cfg(feature = "test-names")]
mod given {
    use std::borrow::Cow;
    use std::cell::RefCell;

    use pappaya_syntax::ast::{Item, Mode, Program};
    use pappaya_syntax::parse;

    use crate::builtins::{Callable, Returns, Slot};
    use crate::env::item_name;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct LaterBuiltin {
        pub name: &'static str,
        pub params: &'static [(Mode, Slot)],
        pub returns: Returns,
        pub definition: &'static str,
    }

    thread_local! {
        static LATER_BUILTINS: RefCell<Vec<LaterBuiltin>> = const { RefCell::new(Vec::new()) };
    }

    struct Restore(Vec<LaterBuiltin>);

    impl Drop for Restore {
        fn drop(&mut self) {
            LATER_BUILTINS.set(std::mem::take(&mut self.0));
        }
    }

    pub fn with_later_builtins<T>(later: &[LaterBuiltin], run: impl FnOnce() -> T) -> T {
        let _restore = Restore(LATER_BUILTINS.replace(later.to_vec()));
        run()
    }

    fn later(name: &str) -> Option<LaterBuiltin> {
        LATER_BUILTINS.with_borrow(|later| later.iter().find(|b| b.name == name).copied())
    }

    pub(crate) fn callable(name: &str) -> Option<Callable> {
        later(name).map(|b| Callable {
            name: b.name,
            params: b.params,
            returns: b.returns,
            reserved: false,
        })
    }

    fn definition_of(later: LaterBuiltin) -> Vec<Item> {
        let items = match parse(later.definition) {
            Ok(program) => program.items,
            Err(error) => panic!(
                "the later built-in `{}` is defined by code that does not parse: {}",
                later.name, error.message
            ),
        };
        let matches_its_entry = matches!(
            items.as_slice(),
            [Item::Function(function)]
                if function.name.text == later.name && function.params.len() == later.params.len()
        );
        assert!(
            matches_its_entry,
            "the later built-in `{}` must be defined by one function of that name taking {} arguments",
            later.name,
            later.params.len()
        );
        items
    }

    pub(crate) fn with_later_definitions(program: &Program) -> Cow<'_, Program> {
        let defines = |name: &str| {
            program
                .items
                .iter()
                .any(|item| item_name(item).text == name)
        };
        let added: Vec<Item> = LATER_BUILTINS
            .with_borrow(Clone::clone)
            .into_iter()
            .filter(|later| !defines(later.name))
            .flat_map(definition_of)
            .collect();
        if added.is_empty() {
            return Cow::Borrowed(program);
        }
        Cow::Owned(Program {
            items: program.items.iter().cloned().chain(added).collect(),
        })
    }
}

#[cfg(feature = "test-names")]
pub use given::{LaterBuiltin, with_later_builtins};

#[cfg(feature = "test-names")]
pub(crate) fn callable(name: &str) -> Option<Callable> {
    given::callable(name)
}

#[cfg(not(feature = "test-names"))]
pub(crate) fn callable(_name: &str) -> Option<Callable> {
    None
}

#[cfg(feature = "test-names")]
pub(crate) fn with_later_definitions(program: &Program) -> Cow<'_, Program> {
    given::with_later_definitions(program)
}

#[cfg(not(feature = "test-names"))]
pub(crate) fn with_later_definitions(program: &Program) -> Cow<'_, Program> {
    Cow::Borrowed(program)
}
