use pappaya_check::resolved::Handle;
use pappaya_check::{
    BuiltinReturns as Returns, builtin_returns, builtin_takes_a_handle, is_reserved_builtin,
};

use super::ty::{BOOL, INT, IO_ERROR, LIST, OPTION, RESULT, STRING, Ty, Typed, UNIT, first_arg};

const PHRASE_BUILTINS: &[&str] = &[
    "len",
    "to_string",
    "substring",
    "parse_int",
    "contains",
    "starts_with",
    "is_digit",
    "read_line",
    "read_all",
    "read_file",
    "write_file",
    "rename_file",
    "print",
    "write",
];

const CONDITION_BUILTINS: &[&str] = &["contains", "starts_with", "is_digit"];

const IO_OPTIONS: &[(&str, &str)] = &[
    ("NotFound", "missing"),
    ("Denied", "denied"),
    ("NotText", "binary"),
    ("Failed", "failed"),
];

pub(super) fn is_builtin(name: &str) -> bool {
    builtin_returns(name).is_some()
}

pub(super) fn is_reserved(name: &str) -> bool {
    is_reserved_builtin(name)
}

pub(super) fn is_phrase_builtin(name: &str) -> bool {
    PHRASE_BUILTINS.contains(&name)
}

pub(super) fn uses_handle(name: &str) -> bool {
    builtin_takes_a_handle(name)
}

pub(super) fn is_condition_builtin(name: &str) -> bool {
    CONDITION_BUILTINS.contains(&name)
}

pub(super) fn is_builtin_type(name: &str) -> bool {
    crate::names::is_builtin_type(name)
}

pub(super) fn is_said_as_a_plain_phrase(name: &str) -> bool {
    PHRASE_BUILTINS.contains(&name) && !builtin_takes_a_handle(name)
}

pub(super) fn is_handle(name: &str) -> bool {
    Handle::named(name).is_some()
}

pub(super) fn is_handle_type(ty: Option<&Ty>) -> bool {
    ty.is_some_and(|ty| is_handle(&ty.name))
}

pub(super) fn spoken_builtin(name: &str) -> String {
    name.replace('_', " ")
}

pub(super) fn is_spoken_builtin(spoken: &str) -> bool {
    is_reserved(&spoken.replace(' ', "_")) && !spoken.contains('_')
}

pub(super) fn io_option_spoken(option: &str) -> Option<&'static str> {
    IO_OPTIONS
        .iter()
        .find(|(strict, _)| *strict == option)
        .map(|(_, spoken)| *spoken)
}

pub(super) fn is_io_option_spoken(spoken: &str) -> bool {
    IO_OPTIONS.iter().any(|(_, said)| *said == spoken)
}

pub(super) fn builtin_type(name: &str, first: Option<&Ty>) -> Typed {
    Some(returned(builtin_returns(name)?, first))
}

fn returned(returns: Returns, first: Option<&Ty>) -> Ty {
    let text = || Some(Ty::plain(STRING));
    match returns {
        Returns::Int => Ty::plain(INT),
        Returns::Str => Ty::plain(STRING),
        Returns::Bool => Ty::plain(BOOL),
        Returns::Unit => Ty::plain(UNIT),
        Returns::ListOfStr => Ty::of(LIST, vec![text()]),
        Returns::OptionOfInt => Ty::of(OPTION, vec![Some(Ty::plain(INT))]),
        Returns::OptionOfItem => Ty::of(OPTION, vec![first_arg(first)]),
        Returns::LineOrIoError => Ty::of(
            RESULT,
            vec![
                Some(Ty::of(OPTION, vec![text()])),
                Some(Ty::plain(IO_ERROR)),
            ],
        ),
        Returns::StrOrIoError => Ty::text_or_io_error(),
        Returns::UnitOrIoError => Ty::unit_or_io_error(),
    }
}
