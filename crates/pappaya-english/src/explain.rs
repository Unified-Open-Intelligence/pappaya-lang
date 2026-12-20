use pappaya_diag::Code;

use crate::sayback::Words;

pub struct Explained {
    pub message: String,
}

type Say = fn(&Words, &[&str]) -> Explained;

struct Template {
    code: Code,
    pattern: &'static str,
    say: Say,
}

const TEMPLATES: [Template; 68] = [
    Template {
        code: Code::TypeMismatch,
        pattern: "`-` needs an Int or a Float, found {}",
        say: |w, p| {
            said(format!(
                "the negative of a value needs a number or a decimal, but this is {}",
                found(w, p[0])
            ))
        },
    },
    Template {
        code: Code::TypeMismatch,
        pattern: "`{}` needs {}, found {}",
        say: |w, p| operator_mismatch(w, p[0], p[2]),
    },
    Template {
        code: Code::TypeMismatch,
        pattern: "expected Stdout or Stderr, found {}",
        say: |w, p| {
            said(format!(
                "this needs the standard output or the standard error, but this is {}",
                found(w, p[0])
            ))
        },
    },
    Template {
        code: Code::TypeMismatch,
        pattern: "expected a List, found {}",
        say: |w, p| said(format!("this needs a list, but this is {}", found(w, p[0]))),
    },
    Template {
        code: Code::TypeMismatch,
        pattern: "expected a String or a List, found {}",
        say: |w, p| {
            said(format!(
                "this needs a text or a list, but this is {}",
                found(w, p[0])
            ))
        },
    },
    Template {
        code: Code::TypeMismatch,
        pattern: "expected {}, found {}",
        say: |w, p| mismatch(w, p[0], p[1]),
    },
    Template {
        code: Code::TypeMismatch,
        pattern: "this function has no result type, so `return` takes no value",
        say: |_, _| {
            said("this procedure gives nothing back, so Give back has no value to give".to_string())
        },
    },
    Template {
        code: Code::TypeMismatch,
        pattern: "this function returns {}, so `return` needs a value",
        say: |w, p| {
            let kind = found(w, p[0]);
            said(format!(
                "this procedure gives back {kind}, so it cannot stop without one"
            ))
        },
    },
    Template {
        code: Code::UncoveredCase,
        pattern: "a match on {} needs a catch-all `_` case",
        say: |w, p| {
            said(format!(
                "a depending on {} has no case for the values no other case names",
                found(w, p[0])
            ))
        },
    },
    Template {
        code: Code::UncoveredCase,
        pattern: "this match does not cover {}; add the missing case(s) or a `_` case",
        say: |w, p| {
            let missing: Vec<String> = p[0]
                .split(", ")
                .map(|case| case_words(w, case.trim_matches('`')))
                .collect();
            said(format!(
                "this depending on has no case for {}, and no Otherwise",
                or_list(&missing)
            ))
        },
    },
    Template {
        code: Code::RecordFieldMismatch,
        pattern: "`{}` is missing field(s) {}",
        say: |w, p| {
            let fields: Vec<String> = p[1]
                .split(", ")
                .map(|field| format!("the {}", w.value(field.trim_matches('`'))))
                .collect();
            said(format!(
                "a new {} needs a value for every field, and {} has none",
                w.kind(p[0]),
                and_list(&fields)
            ))
        },
    },
    Template {
        code: Code::RecordFieldMismatch,
        pattern: "field `{}` is given twice",
        say: |w, p| said(format!("the {} is given twice", w.value(p[0]))),
    },
    Template {
        code: Code::RecordFieldMismatch,
        pattern: "record `{}` has no field `{}`",
        say: |w, p| said(format!("a {} has no {}", w.kind(p[0]), w.value(p[1]))),
    },
    Template {
        code: Code::CannotInfer,
        pattern: "cannot infer the full type of {}; write the type, as in `let x: {} = ...;`",
        say: |_, _| unknown_kind(),
    },
    Template {
        code: Code::CannotInfer,
        pattern: "cannot infer the type of {}; {}",
        say: |_, _| unknown_kind(),
    },
    Template {
        code: Code::DuplicateDefinition,
        pattern: "`{}` is a built-in name and cannot be redefined",
        say: |w, p| {
            if crate::names::is_builtin_type(p[0]) {
                said(format!(
                    "'{}' is the name of a kind built into the core, so no kind the program defines can have it",
                    p[0]
                ))
            } else {
                said(format!(
                    "{} is the name of a built-in procedure, so no procedure the program defines can have it",
                    w.procedure(p[0])
                ))
            }
        },
    },
    Template {
        code: Code::UnknownType,
        pattern: "`{}` needs one type argument, as in `{}[Int]`",
        say: |_, p| built_in_kind_named(p[0]),
    },
    Template {
        code: Code::UnknownType,
        pattern: "`{}` needs two type arguments, as in `{}[Int, String]`",
        say: |_, p| built_in_kind_named(p[0]),
    },
    Template {
        code: Code::UnknownType,
        pattern: "`{}` takes no type arguments",
        say: |_, p| built_in_kind_named(p[0]),
    },
    Template {
        code: Code::DuplicateDefinition,
        pattern: "`{}` is already defined in this function",
        say: |w, p| {
            let name = w.value(p[0]);
            said(format!(
                "the {name} is already made here, so it cannot be made again"
            ))
        },
    },
    Template {
        code: Code::DuplicateDefinition,
        pattern: "`{}` is already defined",
        say: |w, p| said(format!("{} already names something", w.value(p[0]))),
    },
    Template {
        code: Code::DuplicateDefinition,
        pattern: "{} `{}` is defined twice",
        say: |w, p| {
            said(format!(
                "two {} are named {}",
                plural_of_part(p[0]),
                w.value(p[1])
            ))
        },
    },
    Template {
        code: Code::ForNeedsList,
        pattern: "`for` needs a List, found {}",
        say: |w, p| {
            said(format!(
                "for each needs a list, but this is {}",
                found(w, p[0])
            ))
        },
    },
    Template {
        code: Code::BadIndex,
        pattern: "a list index must be an Int, found {}",
        say: |w, p| {
            said(format!(
                "a position is a whole number, but this is {}",
                found(w, p[0])
            ))
        },
    },
    Template {
        code: Code::BadIndex,
        pattern: "only a List can be indexed, found {}",
        say: |w, p| {
            said(format!(
                "only a list has an item at a position, but this is {}",
                found(w, p[0])
            ))
        },
    },
    Template {
        code: Code::MissingReturn,
        pattern: "`{}` may reach its end without returning a {}",
        say: |w, p| Explained {
            message: format!(
                "{} may reach its end without giving back {}",
                w.procedure(p[0]),
                found(w, p[1])
            ),
        },
    },
    Template {
        code: Code::ImmutableAssignment,
        pattern: "`{}` is declared with `let` and cannot change; declare it with `var`",
        say: |w, p| {
            let name = w.value(p[0]);
            said(format!("the {name} was made with Let, so it cannot change"))
        },
    },
    Template {
        code: Code::ImmutableAssignment,
        pattern: "parameter `{}` is read-only; mark it `inout` to change the caller's value, or copy it into a `var`",
        say: |w, p| {
            let name = w.value(p[0]);
            said(format!(
                "the {name} is a parameter its procedure only reads, so it cannot change"
            ))
        },
    },
    Template {
        code: Code::ImmutableAssignment,
        pattern: "loop item `{}` cannot change; copy it into a `var`",
        say: |w, p| copy_it(&w.value(p[0]), "an item a for each takes"),
    },
    Template {
        code: Code::ImmutableAssignment,
        pattern: "`{}` is bound by a match case and cannot change; copy it into a `var`",
        say: |w, p| copy_it(&w.value(p[0]), "a value a case names"),
    },
    Template {
        code: Code::MisplacedTry,
        pattern: "`?` can only be used in a function that returns a Result, and this one returns {}",
        say: |w, p| {
            said(format!(
                "this can fail, but its procedure gives back {} and has no failure to pass on",
                found(w, p[0])
            ))
        },
    },
    Template {
        code: Code::MisplacedTry,
        pattern: "`?` works only on a Result, found {}",
        say: |w, p| {
            said(format!(
                "only an outcome that can fail has a failure to pass on, but this is {}",
                found(w, p[0])
            ))
        },
    },
    Template {
        code: Code::MisplacedTry,
        pattern: "`?` would return Err({}), but this function's error type is {}; match on the Result and convert the error",
        say: |w, p| Explained {
            message: format!(
                "this can fail with {}, but its procedure fails only with {}",
                found(w, p[0]),
                found(w, p[1])
            ),
        },
    },
    Template {
        code: Code::InoutNotMutablePlace,
        pattern: "an `inout` argument must be a mutable place: a `var` local, an `inout` or `sink` parameter, or a field or item of one",
        say: |_, _| {
            said(
                "a changed parameter needs a place that can change, and this is not one"
                    .to_string(),
            )
        },
    },
    Template {
        code: Code::NestedTooDeeply,
        pattern: "brackets are nested more than {} levels deep; split this into smaller functions or `let` steps",
        say: |_, p| said(format!("this has brackets nested more than {} deep", p[0])),
    },
    Template {
        code: Code::NestedTooDeeply,
        pattern: "this is nested more than {} levels deep; split it into smaller functions or `let` steps",
        say: |_, p| said(format!("this nests more than {} levels deep", p[0])),
    },
    Template {
        code: Code::UnknownType,
        pattern: "unknown choice `{}`",
        say: |w, p| {
            said(format!(
                "there is no kind named {}: no sentence defines it",
                w.kind(p[0])
            ))
        },
    },
    Template {
        code: Code::UnknownType,
        pattern: "unknown type `{}`",
        say: |w, p| {
            said(format!(
                "there is no kind named {}: no sentence defines it",
                w.kind(p[0])
            ))
        },
    },
    Template {
        code: Code::UnknownType,
        pattern: "unknown record `{}`",
        say: |w, p| {
            said(format!(
                "there is no kind named {}: no sentence defines it",
                w.kind(p[0])
            ))
        },
    },
    Template {
        code: Code::PatternMismatch,
        pattern: "`None` matches an Option, but the matched value is {}",
        say: |w, p| {
            said(format!(
                "no value is a case only for an optional value, but this depends on {}",
                found(w, p[0])
            ))
        },
    },
    Template {
        code: Code::PatternMismatch,
        pattern: "`{}` matches {}, but the matched value is {}",
        say: |w, p| {
            said(format!(
                "the case {} does not fit {}",
                case_words(w, p[0]),
                found(w, p[2])
            ))
        },
    },
    Template {
        code: Code::PatternMismatch,
        pattern: "this pattern is a {}, but the matched value is {}",
        say: |w, p| {
            said(format!(
                "this case is {}, but the value it depends on is {}",
                found(w, p[0]),
                found(w, p[1])
            ))
        },
    },
    Template {
        code: Code::PatternMismatch,
        pattern: "this pattern is an option of `{}`, but the matched value is {}",
        say: |w, p| {
            said(format!(
                "this case is an option of {}, but the value it depends on is {}",
                a(&w.kind(p[0])),
                found(w, p[1])
            ))
        },
    },
    Template {
        code: Code::HandleMisused,
        pattern: "`{}` is a handle type; it can only be the type of a function parameter",
        say: |_, _| {
            said("a stream or the file system is only ever a procedure's parameter".to_string())
        },
    },
    Template {
        code: Code::HandleMisused,
        pattern: "`{}` is a {} handle; a handle can only be passed as an argument to a function",
        say: |_, _| {
            said("a stream or the file system is only ever passed to a procedure".to_string())
        },
    },
    Template {
        code: Code::HandleMisused,
        pattern: "a {} argument must be the name of a handle parameter",
        say: |_, _| {
            said("this procedure needs the stream or the file system its caller was given, and this is not one".to_string())
        },
    },
    Template {
        code: Code::WrongOptionValueCount,
        pattern: "`{}.{}` carries {} value(s), but this pattern names {}",
        say: |w, p| {
            said(format!(
                "the option {} holds {} value(s), but this case names {}",
                w.option(p[0], p[1]),
                p[2],
                p[3]
            ))
        },
    },
    Template {
        code: Code::WrongOptionValueCount,
        pattern: "`{}.{}` carries {} value(s), found {}",
        say: |w, p| {
            said(format!(
                "the option {} holds {} value(s), but {} are given",
                w.option(p[0], p[1]),
                p[2],
                p[3]
            ))
        },
    },
    Template {
        code: Code::UseAfterSink,
        pattern: "`{}` was given away with `sink`; assign it a new value before using it again",
        say: |w, p| {
            let name = w.value(p[0]);
            said(format!(
                "the {name} was given to a procedure that takes it, so it has no value now"
            ))
        },
    },
    Template {
        code: Code::UseAfterSink,
        pattern: "this value is given away with `sink` inside a loop and not assigned again before the loop body ends",
        say: |_, _| {
            said("this value is given to a procedure that takes it, inside a loop, and has no new value when the loop goes round".to_string())
        },
    },
    Template {
        code: Code::UnknownOption,
        pattern: "choice `{}` has no option `{}`",
        say: |w, p| {
            said(format!(
                "a {} has no option {}",
                w.kind(p[0]),
                w.value(p[1])
            ))
        },
    },
    Template {
        code: Code::UnknownField,
        pattern: "record `{}` has no field `{}`",
        say: |w, p| said(format!("a {} has no {}", w.kind(p[0]), w.value(p[1]))),
    },
    Template {
        code: Code::UnknownField,
        pattern: "{} has no fields, so it has no `{}`",
        say: |w, p| {
            said(format!(
                "{} has no fields, so it has no {}",
                found(w, p[0]),
                w.value(p[1])
            ))
        },
    },
    Template {
        code: Code::GlobalMutableState,
        pattern: "`var {}` at the top level is global mutable state; use `let` for a constant",
        say: |_, _| {
            said(
                "a constant never changes, and a value that changes is a local made with Start"
                    .to_string(),
            )
        },
    },
    Template {
        code: Code::GlobalMutableState,
        pattern: "the constant `{}` must be a single literal",
        say: |_, _| {
            said("a constant is one term: a number, a decimal, a text, true or false".to_string())
        },
    },
    Template {
        code: Code::ExclusivityViolation,
        pattern: "`{}` is passed `inout`, so it cannot appear anywhere else in the same call",
        say: |w, p| {
            said(format!(
                "this call changes the {}, so it cannot also be given anywhere else in the call",
                w.value(p[0])
            ))
        },
    },
    Template {
        code: Code::ExclusivityViolation,
        pattern: "`{}` is passed `inout` in this statement, so it cannot also be assigned here",
        say: |w, p| {
            said(format!(
                "this call changes the {}, so the same sentence cannot also set it",
                w.value(p[0])
            ))
        },
    },
    Template {
        code: Code::BadMain,
        pattern: "a program needs `function main()`",
        say: |_, _| said("a program needs statements to run, and this one has none".to_string()),
    },
    Template {
        code: Code::BadMain,
        pattern: "`main` cannot take a {} parameter; it takes only `Stdin`, `Stdout`, `Stderr`, `Fs` and `List[String]`",
        say: |w, p| {
            said(format!(
                "the program is given only its arguments, its streams and the file system, not {}",
                found(w, p[0])
            ))
        },
    },
    Template {
        code: Code::WrongArgumentCount,
        pattern: "`{}` takes {} argument(s), found {}",
        say: |w, p| {
            said(format!(
                "{} takes {} value(s), but {} are given",
                w.procedure(p[0]),
                p[1],
                p[2]
            ))
        },
    },
    Template {
        code: Code::UnknownName,
        pattern: "unknown {} `{}`",
        say: |w, p| said(format!("nothing named {} exists here", w.value(p[1]))),
    },
    Template {
        code: Code::UnknownFunction,
        pattern: "unknown function `{}`",
        say: |w, p| {
            said(format!(
                "there is no procedure named {}: no sentence defines it",
                w.procedure(p[0])
            ))
        },
    },
    Template {
        code: Code::ModeMarkerMismatch,
        pattern: "this argument is marked {}, but the parameter takes {}",
        say: |_, p| {
            said(format!(
                "this value is passed {}, but the procedure's head says {}",
                mode_words(p[0]),
                mode_words(p[1])
            ))
        },
    },
    Template {
        code: Code::MissingModeMarker,
        pattern: "this parameter is `{}`, so mark the argument `{}`",
        say: |_, p| {
            said(format!(
                "the procedure's head says this value is {}, so it needs a place that can be {}",
                mode_words(p[0]),
                mode_words(p[0])
            ))
        },
    },
    Template {
        code: Code::InputAskedTwice,
        pattern: "`main` asks for {} twice; it may ask for each at most once",
        say: |w, p| {
            said(format!(
                "the program is given {} twice, and it is given each stream once",
                found(w, p[0])
            ))
        },
    },
    Template {
        code: Code::HandleMode,
        pattern: "`{}` is a {} handle, so it takes no `{}`; modes on handles wait for the effects chapter",
        say: |_, _| said("a stream or the file system is never changed or taken".to_string()),
    },
    Template {
        code: Code::HandleMode,
        pattern: "`{}` receives the command-line arguments from the host, so it takes no `{}`",
        say: |_, _| said("the program's arguments are never changed or taken".to_string()),
    },
    Template {
        code: Code::ConditionNotBool,
        pattern: "a condition must be a Bool, found {}",
        say: |w, p| {
            said(format!(
                "a condition is true or false, but this is {}",
                found(w, p[0])
            ))
        },
    },
];
pub fn core_message_patterns() -> impl Iterator<Item = (&'static str, &'static str)> {
    TEMPLATES.iter().map(|t| (t.code.id(), t.pattern))
}

pub fn explained_by(code: &str, message: &str) -> Option<&'static str> {
    TEMPLATES
        .iter()
        .find(|t| t.code.id() == code && captures(t.pattern, message).is_some())
        .map(|t| t.pattern)
}

pub(crate) fn core(words: &Words, code: Code, message: &str) -> Explained {
    TEMPLATES
        .iter()
        .filter(|t| t.code == code)
        .find_map(|t| captures(t.pattern, message).map(|parts| (t.say)(words, &parts)))
        .unwrap_or_else(|| said(UNEXPLAINED.to_string()))
}

const UNEXPLAINED: &str = "the core refuses what this sentence makes, for a reason this chapter does not yet put into words";

fn built_in_kind_named(name: &str) -> Explained {
    said(format!(
        "'{name}' is the name of a kind built into the core, which this kind cannot share"
    ))
}

fn captures<'m>(pattern: &str, message: &'m str) -> Option<Vec<&'m str>> {
    let pieces: Vec<&str> = pattern.split("{}").collect();
    let (last, middle) = pieces.split_last()?;
    let mut rest = message.strip_prefix(pieces[0])?;
    if middle.is_empty() {
        return rest.is_empty().then(Vec::new);
    }
    let mut parts = Vec::new();
    for piece in &middle[1..] {
        let at = rest.find(piece)?;
        parts.push(&rest[..at]);
        rest = &rest[at + piece.len()..];
    }
    parts.push(rest.strip_suffix(last)?);
    parts.iter().all(|part| !part.is_empty()).then_some(parts)
}

fn said(message: String) -> Explained {
    Explained { message }
}

fn mismatch(words: &Words, want_written: &str, found_written: &str) -> Explained {
    let want = words.kind(want_written);
    let missing = if found_written == "Option[?]" {
        ", which may be missing"
    } else {
        ""
    };
    said(format!(
        "this place needs {}, but the value here is {}{missing}",
        a(&want),
        found(words, found_written)
    ))
}

fn operator_mismatch(words: &Words, symbol: &str, found_written: &str) -> Explained {
    let (name, needs) = operator(symbol);
    let sides: Vec<&str> = match split_pair(found_written) {
        Some((left, right)) => vec![left, right],
        None => vec![found_written],
    };
    let found = sides
        .iter()
        .map(|side| found(words, side))
        .collect::<Vec<_>>()
        .join(" and ");
    said(format!(
        "{name} needs {needs}, but here it has {found}{}",
        why_not(words, symbol, &sides)
    ))
}

fn why_not(words: &Words, symbol: &str, sides: &[&str]) -> &'static str {
    let comparison = matches!(symbol, "<" | ">" | "<=" | ">=");
    if sides.iter().any(|side| side.starts_with("Option[")) {
        ", and a value that may be missing is not used as it is"
    } else if sides.iter().any(|side| side.starts_with("Result[")) {
        ", and a value that may be a failure is not used as it is"
    } else if comparison && sides.iter().any(|side| words.is_choice(side)) {
        ", and choices are compared only with is or is not"
    } else {
        ""
    }
}

fn operator(symbol: &str) -> (&'static str, &'static str) {
    const SAME: &str = "two values of the same kind";
    const ARITHMETIC: &str = "two numbers or two decimals";
    match symbol {
        "+" => ("plus", ARITHMETIC),
        "-" => ("minus", ARITHMETIC),
        "*" => ("times", ARITHMETIC),
        "/" => ("divided by", ARITHMETIC),
        "%" => ("the remainder", "two whole numbers"),
        "<" | ">" | "<=" | ">=" => ("a comparison", "two numbers, two decimals or two texts"),
        "and" | "or" => ("joining conditions", SAME),
        _ => ("is", SAME),
    }
}

fn split_pair(found: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    for (at, c) in found.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            ' ' if depth == 0 && found[at..].starts_with(" and ") => {
                return Some((&found[..at], &found[at + " and ".len()..]));
            }
            _ => {}
        }
    }
    None
}

fn unknown_kind() -> Explained {
    said("the kind of this value cannot be worked out".to_string())
}

fn copy_it(name: &str, what: &str) -> Explained {
    said(format!("{name} is {what}, so it cannot change"))
}

fn case_words(words: &Words, case: &str) -> String {
    match case {
        "None" => "no value".to_string(),
        "Some" | "Some(_)" => "some value".to_string(),
        "Ok" | "Ok(_)" => "success".to_string(),
        "Err" | "Err(_)" => "failure".to_string(),
        "true" | "false" => case.to_string(),
        _ => match case.split_once('.') {
            Some((kind, option)) => words.option(kind, option.trim_end_matches("(_)")),
            None => words.value(case),
        },
    }
}

fn mode_words(marker: &str) -> &'static str {
    match marker.trim_matches('`') {
        "inout" => "changed",
        "sink" => "taken",
        _ => "only read",
    }
}

fn plural_of_part(part: &str) -> &'static str {
    match part {
        "field" => "fields",
        "option" => "options",
        "parameter" => "parameters",
        _ => "definitions",
    }
}

fn found(words: &Words, written: &str) -> String {
    match written {
        "?" => "a value of a kind not yet known".to_string(),
        "Option[?]" => "no value".to_string(),
        "List[?]" => "an empty list".to_string(),
        _ if written.starts_with("Result[?,") => "a failure".to_string(),
        _ if written.starts_with("Result[") && written.ends_with(", ?]") => "a success".to_string(),
        _ => a(&words.kind(written)),
    }
}

pub(crate) fn a(kind: &str) -> String {
    match kind {
        "text" | "nothing" | "true or false" => kind.to_string(),
        _ if kind.starts_with(['a', 'e', 'i', 'o', 'u']) => format!("an {kind}"),
        _ => format!("a {kind}"),
    }
}

fn and_list(items: &[String]) -> String {
    joined(items, "and")
}

fn or_list(items: &[String]) -> String {
    joined(items, "or")
}

fn joined(items: &[String], word: &str) -> String {
    match items.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, before)) => format!("{} {word} {last}", before.join(", ")),
        None => String::new(),
    }
}
