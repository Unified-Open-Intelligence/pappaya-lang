use pappaya_syntax::ast::Mode;

use crate::later;
use crate::resolved::Builtin as Resolved;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Int,
    Str,
    ListOfStr,
    ListOfAny,
    ItemOfList,
    StrOrList,
    Stdin,
    Output,
    Fs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Returns {
    Int,
    Str,
    Bool,
    Unit,
    ListOfStr,
    OptionOfInt,
    OptionOfItem,
    LineOrIoError,
    StrOrIoError,
    UnitOrIoError,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Target {
    Always(Resolved),
    LengthOfArgument,
}

#[derive(Debug)]
pub(crate) struct Builtin {
    pub(crate) name: &'static str,
    pub(crate) params: &'static [(Mode, Slot)],
    pub(crate) returns: Returns,
    pub(crate) target: Target,
}

const fn read(slot: Slot) -> (Mode, Slot) {
    (Mode::Read, slot)
}

pub(crate) const BUILTINS: &[Builtin] = &[
    Builtin {
        name: "len",
        params: &[read(Slot::StrOrList)],
        returns: Returns::Int,
        target: Target::LengthOfArgument,
    },
    Builtin {
        name: "chars",
        params: &[read(Slot::Str)],
        returns: Returns::ListOfStr,
        target: Target::Always(Resolved::Chars),
    },
    Builtin {
        name: "split_words",
        params: &[read(Slot::Str)],
        returns: Returns::ListOfStr,
        target: Target::Always(Resolved::SplitWords),
    },
    Builtin {
        name: "split",
        params: &[read(Slot::Str), read(Slot::Str)],
        returns: Returns::ListOfStr,
        target: Target::Always(Resolved::Split),
    },
    Builtin {
        name: "join",
        params: &[read(Slot::ListOfStr), read(Slot::Str)],
        returns: Returns::Str,
        target: Target::Always(Resolved::Join),
    },
    Builtin {
        name: "contains",
        params: &[read(Slot::Str), read(Slot::Str)],
        returns: Returns::Bool,
        target: Target::Always(Resolved::Contains),
    },
    Builtin {
        name: "starts_with",
        params: &[read(Slot::Str), read(Slot::Str)],
        returns: Returns::Bool,
        target: Target::Always(Resolved::StartsWith),
    },
    Builtin {
        name: "substring",
        params: &[read(Slot::Str), read(Slot::Int), read(Slot::Int)],
        returns: Returns::Str,
        target: Target::Always(Resolved::Substring),
    },
    Builtin {
        name: "to_lower",
        params: &[read(Slot::Str)],
        returns: Returns::Str,
        target: Target::Always(Resolved::ToLower),
    },
    Builtin {
        name: "trim",
        params: &[read(Slot::Str)],
        returns: Returns::Str,
        target: Target::Always(Resolved::Trim),
    },
    Builtin {
        name: "is_digit",
        params: &[read(Slot::Str)],
        returns: Returns::Bool,
        target: Target::Always(Resolved::IsDigit),
    },
    Builtin {
        name: "parse_int",
        params: &[read(Slot::Str)],
        returns: Returns::OptionOfInt,
        target: Target::Always(Resolved::ParseInt),
    },
    Builtin {
        name: "to_string",
        params: &[read(Slot::Int)],
        returns: Returns::Str,
        target: Target::Always(Resolved::ToString),
    },
    Builtin {
        name: "push",
        params: &[(Mode::Inout, Slot::ListOfAny), read(Slot::ItemOfList)],
        returns: Returns::Unit,
        target: Target::Always(Resolved::Push),
    },
    Builtin {
        name: "get",
        params: &[read(Slot::ListOfAny), read(Slot::Int)],
        returns: Returns::OptionOfItem,
        target: Target::Always(Resolved::Get),
    },
    Builtin {
        name: "checked_add",
        params: &[read(Slot::Int), read(Slot::Int)],
        returns: Returns::OptionOfInt,
        target: Target::Always(Resolved::CheckedAdd),
    },
    Builtin {
        name: "checked_sub",
        params: &[read(Slot::Int), read(Slot::Int)],
        returns: Returns::OptionOfInt,
        target: Target::Always(Resolved::CheckedSub),
    },
    Builtin {
        name: "checked_mul",
        params: &[read(Slot::Int), read(Slot::Int)],
        returns: Returns::OptionOfInt,
        target: Target::Always(Resolved::CheckedMul),
    },
    Builtin {
        name: "min",
        params: &[read(Slot::Int), read(Slot::Int)],
        returns: Returns::Int,
        target: Target::Always(Resolved::Min),
    },
    Builtin {
        name: "max",
        params: &[read(Slot::Int), read(Slot::Int)],
        returns: Returns::Int,
        target: Target::Always(Resolved::Max),
    },
    Builtin {
        name: "abs",
        params: &[read(Slot::Int)],
        returns: Returns::Int,
        target: Target::Always(Resolved::Abs),
    },
    Builtin {
        name: "clamp",
        params: &[read(Slot::Int), read(Slot::Int), read(Slot::Int)],
        returns: Returns::Int,
        target: Target::Always(Resolved::Clamp),
    },
    Builtin {
        name: "read_line",
        params: &[read(Slot::Stdin)],
        returns: Returns::LineOrIoError,
        target: Target::Always(Resolved::ReadLine),
    },
    Builtin {
        name: "read_all",
        params: &[read(Slot::Stdin)],
        returns: Returns::StrOrIoError,
        target: Target::Always(Resolved::ReadAll),
    },
    Builtin {
        name: "print",
        params: &[read(Slot::Output), read(Slot::Str)],
        returns: Returns::Unit,
        target: Target::Always(Resolved::Print),
    },
    Builtin {
        name: "write",
        params: &[read(Slot::Output), read(Slot::Str)],
        returns: Returns::Unit,
        target: Target::Always(Resolved::Write),
    },
    Builtin {
        name: "read_file",
        params: &[read(Slot::Fs), read(Slot::Str)],
        returns: Returns::StrOrIoError,
        target: Target::Always(Resolved::ReadFile),
    },
    Builtin {
        name: "write_file",
        params: &[read(Slot::Fs), read(Slot::Str), read(Slot::Str)],
        returns: Returns::UnitOrIoError,
        target: Target::Always(Resolved::WriteFile),
    },
];

pub(crate) const ADDED: &[Builtin] = &[Builtin {
    name: "rename_file",
    params: &[read(Slot::Fs), read(Slot::Str), read(Slot::Str)],
    returns: Returns::UnitOrIoError,
    target: Target::Always(Resolved::RenameFile),
}];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Callable {
    pub name: &'static str,
    pub params: &'static [(Mode, Slot)],
    pub returns: Returns,
    pub reserved: bool,
}

pub(crate) fn builtin(name: &str) -> Option<&'static Builtin> {
    BUILTINS.iter().chain(ADDED).find(|b| b.name == name)
}

pub(crate) fn reserved_builtin(name: &str) -> Option<&'static Builtin> {
    BUILTINS.iter().find(|b| b.name == name)
}

pub fn callable_builtin(name: &str) -> Option<Callable> {
    builtin(name)
        .map(|b| Callable {
            name: b.name,
            params: b.params,
            returns: b.returns,
            reserved: reserved_builtin(name).is_some(),
        })
        .or_else(|| later::callable(name))
}

pub fn is_reserved_builtin(name: &str) -> bool {
    callable_builtin(name).is_some_and(|callable| callable.reserved)
}

pub fn builtin_name(name: &str) -> Option<&'static str> {
    callable_builtin(name).map(|b| b.name)
}

pub fn builtin_params(name: &str) -> Option<&'static [(Mode, Slot)]> {
    callable_builtin(name).map(|b| b.params)
}

pub fn builtin_returns(name: &str) -> Option<Returns> {
    callable_builtin(name).map(|b| b.returns)
}

pub fn builtin_takes_a_handle(name: &str) -> bool {
    callable_builtin(name).is_some_and(|b| {
        b.params
            .iter()
            .any(|(_, slot)| matches!(slot, Slot::Stdin | Slot::Output | Slot::Fs))
    })
}

pub fn builtin_function_names() -> impl Iterator<Item = &'static str> {
    BUILTINS.iter().map(|builtin| builtin.name)
}

#[cfg(test)]
mod tests {
    use super::{ADDED, BUILTINS, Builtin, Resolved, Target, callable_builtin};

    fn targets(builtin: &Builtin) -> Vec<Resolved> {
        match builtin.target {
            Target::Always(resolved) => vec![resolved],
            Target::LengthOfArgument => vec![Resolved::TextLength, Resolved::ListLength],
        }
    }

    #[test]
    fn each_built_in_takes_as_many_arguments_as_the_one_it_resolves_to() {
        for builtin in BUILTINS.iter().chain(ADDED) {
            for target in targets(builtin) {
                assert_eq!(builtin.params.len(), target.arity(), "{}", builtin.name);
            }
        }
    }

    #[test]
    fn every_resolved_built_in_is_listed_once_and_reached_from_a_name() {
        let reached: Vec<Resolved> = BUILTINS.iter().chain(ADDED).flat_map(targets).collect();
        for builtin in Resolved::ALL {
            assert_eq!(
                Resolved::ALL.iter().filter(|&&b| b == builtin).count(),
                1,
                "{builtin:?} is listed more than once"
            );
            assert!(reached.contains(&builtin), "no name reaches {builtin:?}");
        }
        for target in reached {
            assert!(Resolved::ALL.contains(&target), "{target:?} is not in ALL");
        }
    }

    #[test]
    fn a_built_in_added_after_the_list_is_callable_and_not_reserved() {
        let added: Vec<&str> = ADDED.iter().map(|builtin| builtin.name).collect();
        assert_eq!(added, ["rename_file"]);
        let rename = callable_builtin("rename_file").expect("rename_file ships");
        assert!(!rename.reserved);
        assert!(BUILTINS.iter().all(|builtin| builtin.name != "rename_file"));
    }
}
