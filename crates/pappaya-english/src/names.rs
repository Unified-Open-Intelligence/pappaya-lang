use crate::refusal::GCode;

pub const RESERVED: [&str; 54] = [
    "a",
    "an",
    "and",
    "anything",
    "are",
    "arguments",
    "as",
    "at",
    "be",
    "by",
    "contain",
    "contains",
    "contents",
    "divided",
    "does",
    "failure",
    "false",
    "followed",
    "from",
    "giving",
    "if",
    "in",
    "included",
    "is",
    "it",
    "minus",
    "negative",
    "next",
    "no",
    "not",
    "nothing",
    "of",
    "on",
    "or",
    "otherwise",
    "outcome",
    "plus",
    "position",
    "remainder",
    "rest",
    "result",
    "saying",
    "some",
    "starts",
    "success",
    "the",
    "times",
    "to",
    "true",
    "using",
    "whether",
    "with",
    "without",
    "writing",
];

pub const LIMIT_WORDS: [&str; 11] = [
    "more", "less", "fewer", "over", "under", "least", "most", "up", "exactly", "once", "twice",
];

pub const STATEMENT_HEADS: [&str; 18] = [
    "let",
    "start",
    "set",
    "add",
    "for",
    "while",
    "if",
    "depending",
    "work",
    "stop",
    "give",
    "do",
    "say",
    "ask",
    "read",
    "write",
    "otherwise",
    "each",
];

pub const KIND_WORDS: [&str; 12] = [
    "number", "decimal", "text", "nothing", "list", "lists", "optional", "values", "io", "error",
    "true", "false",
];

const UNITS: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];

const TENS: [&str; 8] = [
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

const STRICT_KEYWORDS: [&str; 21] = [
    "function",
    "struct",
    "enum",
    "let",
    "var",
    "return",
    "if",
    "else",
    "while",
    "for",
    "in",
    "match",
    "inout",
    "sink",
    "true",
    "false",
    "and",
    "or",
    "not",
    "once",
    "cancellable",
];

const BUILTIN_TYPES: [&str; 21] = [
    "Int", "Float", "String", "Bool", "Unit", "List", "Option", "Result", "IoError", "Stdin",
    "Stdout", "Stderr", "Fs", "Some", "None", "Ok", "Err", "NotFound", "Denied", "NotText",
    "Failed",
];

#[derive(Debug, Clone, Copy)]
pub struct Builtin {
    pub name: &'static str,
    pub arity: usize,
}

pub fn builtin(name: &str) -> Option<Builtin> {
    pappaya_check::callable_builtin(name).map(|callable| Builtin {
        name: callable.name,
        arity: callable.params.len(),
    })
}

pub fn spoken_builtin(words: &[String]) -> Option<Builtin> {
    let joined = words.join("_");
    builtin(&joined).filter(|b| !pappaya_check::builtin_takes_a_handle(b.name))
}

pub fn is_reserved_builtin_name(words: &[String]) -> bool {
    pappaya_check::is_reserved_builtin(&words.join("_"))
}

#[cfg(feature = "test-names")]
mod given {
    use std::cell::{Cell, RefCell};

    use super::{Builtin, spoken_builtin};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Synonym {
        pub words: &'static str,
        pub builtin: &'static str,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Readings {
        ProgramNamesWin,
        AllKept,
    }

    thread_local! {
        static SYNONYMS: RefCell<(Vec<Synonym>, Readings)> =
            const { RefCell::new((Vec::new(), Readings::ProgramNamesWin)) };
        static HELD_BACK: Cell<bool> = const { Cell::new(false) };
    }

    struct Restore((Vec<Synonym>, Readings));

    impl Drop for Restore {
        fn drop(&mut self) {
            SYNONYMS.set(std::mem::replace(
                &mut self.0,
                (Vec::new(), Readings::ProgramNamesWin),
            ));
        }
    }

    pub fn with_synonyms<T>(
        synonyms: &[Synonym],
        readings: Readings,
        run: impl FnOnce() -> T,
    ) -> T {
        let _restore = Restore(SYNONYMS.replace((synonyms.to_vec(), readings)));
        run()
    }

    struct Release(bool);

    impl Drop for Release {
        fn drop(&mut self) {
            HELD_BACK.set(self.0);
        }
    }

    fn held_back<T>(read: impl FnOnce() -> T) -> T {
        let _release = Release(HELD_BACK.replace(true));
        read()
    }

    pub fn synonyms_beside(words: &[String], named_already: bool) -> Vec<Builtin> {
        if HELD_BACK.get() {
            return Vec::new();
        }
        let said = words.join(" ");
        SYNONYMS.with_borrow(|(synonyms, readings)| {
            if named_already && *readings == Readings::ProgramNamesWin {
                return Vec::new();
            }
            synonyms
                .iter()
                .filter(|synonym| synonym.words == said)
                .filter_map(|synonym| spoken_builtin(&[synonym.builtin.to_string()]))
                .collect()
        })
    }

    pub fn program_names_first<T>(read: impl Fn() -> T, reads: impl Fn(&T) -> bool) -> T {
        let competing = SYNONYMS.with_borrow(|(synonyms, readings)| {
            synonyms.is_empty() || *readings == Readings::AllKept
        });
        if competing || HELD_BACK.get() {
            return read();
        }
        let without = held_back(&read);
        if reads(&without) { without } else { read() }
    }
}

#[cfg(feature = "test-names")]
pub use given::{Readings, Synonym, program_names_first, synonyms_beside, with_synonyms};

#[cfg(not(feature = "test-names"))]
pub fn synonyms_beside(_words: &[String], _named_already: bool) -> Vec<Builtin> {
    Vec::new()
}

#[cfg(not(feature = "test-names"))]
pub fn program_names_first<T>(read: impl Fn() -> T, _reads: impl Fn(&T) -> bool) -> T {
    read()
}

pub fn is_strict_keyword(word: &str) -> bool {
    STRICT_KEYWORDS.contains(&word)
}

pub const KIND_SPLITTING_WORDS: [&str; 1] = ["has"];

pub const ADJECTIVE_SPLITTING_WORDS: [&str; 1] = ["when"];

pub const PROGRAM_GIVES_BACK: [&str; 3] = ["program", "gives", "back"];

pub fn is_reserved(word: &str) -> bool {
    RESERVED.contains(&word)
}

pub fn is_limit(word: &str) -> bool {
    LIMIT_WORDS.contains(&word)
}

pub fn number_word(word: &str) -> Option<i64> {
    if let Some(unit) = UNITS.iter().position(|u| *u == word) {
        return Some(unit as i64);
    }
    if let Some(ten) = TENS.iter().position(|t| *t == word) {
        return Some(20 + 10 * ten as i64);
    }
    let (ten, unit) = word.split_once('-')?;
    let ten = TENS.iter().position(|t| *t == ten)?;
    let unit = UNITS[1..10].iter().position(|u| *u == unit)?;
    Some(20 + 10 * ten as i64 + unit as i64 + 1)
}

pub fn number_words(words: &[&str]) -> Option<i64> {
    match words {
        [one] => number_word(one),
        [ten, unit] => {
            let tens =
                number_word(ten).filter(|n| *n >= 20 && n % 10 == 0 && TENS.contains(ten))?;
            let units = number_word(unit).filter(|n| (1..10).contains(n) && !unit.contains('-'))?;
            Some(tens + units)
        }
        _ => None,
    }
}

pub fn holds_number(word: &str) -> bool {
    number_word(word).is_some() || word.chars().all(|c| c.is_ascii_digit())
}

pub fn name_problem(words: &[String]) -> Option<GCode> {
    if words.is_empty() {
        return Some(GCode::G0003);
    }
    if words.iter().any(|w| is_reserved(w)) {
        return Some(GCode::G0003);
    }
    if words.iter().any(|w| {
        !w.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            || w.contains('-') && number_word(w).is_none()
    }) {
        return Some(GCode::G0003);
    }
    if words.iter().any(|w| holds_number(w) || is_limit(w)) {
        return Some(GCode::G0004);
    }
    None
}

pub fn lower_name(words: &[String]) -> String {
    avoid_clash(words.join("_"))
}

pub fn upper_name(words: &[String]) -> String {
    let joined: String = words
        .iter()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect();
    avoid_clash(joined)
}

pub fn spoken_key(strict: &str) -> String {
    let base = strict
        .strip_suffix('_')
        .filter(|base| avoid_clash(base.to_string()) == strict)
        .unwrap_or(strict);
    base.replace('_', " ")
}

pub fn is_builtin_type(name: &str) -> bool {
    BUILTIN_TYPES.contains(&name)
}

pub fn avoid_clash(name: String) -> String {
    let clashes = STRICT_KEYWORDS.contains(&name.as_str())
        || BUILTIN_TYPES.contains(&name.as_str())
        || name == "main"
        || pappaya_check::is_reserved_builtin(&name);
    if clashes { name + "_" } else { name }
}

pub fn plural(words: &[String]) -> Vec<String> {
    let mut out = words.to_vec();
    if let Some(last) = out.last_mut() {
        *last = plural_word(last);
    }
    out
}

pub fn plural_word(word: &str) -> String {
    let consonant_y = word.len() > 1
        && word.ends_with('y')
        && !word[..word.len() - 1].ends_with(['a', 'e', 'i', 'o', 'u']);
    if consonant_y {
        format!("{}ies", &word[..word.len() - 1])
    } else if ["s", "x", "z", "ch", "sh"]
        .iter()
        .any(|end| word.ends_with(end))
    {
        format!("{word}es")
    } else {
        format!("{word}s")
    }
}
