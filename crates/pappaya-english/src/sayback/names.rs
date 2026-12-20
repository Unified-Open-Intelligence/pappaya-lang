use crate::names::{KIND_SPLITTING_WORDS, KIND_WORDS, PROGRAM_GIVES_BACK};

use super::analysis::Analysis;
use super::builtins::{
    io_option_spoken, is_io_option_spoken, is_reserved, is_spoken_builtin, spoken_builtin,
};
use super::ty::{BOOL, FLOAT, INT, IO_ERROR, LIST, OPTION, RESULT, STRING, Ty, Typed, UNIT};
use super::words::{
    accepts, is_base_plural, is_kind_word, maps_back, plural_words, quoted, words_of,
};

const UNKNOWN_KIND: &str = "'?'";

impl Analysis<'_> {
    fn value_word(&self, name: &str, upper: bool, procedure: bool) -> Option<String> {
        let words = words_of(name);
        if !accepts(&words, procedure) || maps_back(&words, upper) != name {
            return None;
        }
        let spoken = words.join(" ");
        if is_io_option_spoken(&spoken)
            || (upper && words.starts_with(&PROGRAM_GIVES_BACK.map(String::from)))
        {
            return None;
        }
        if self
            .value_names
            .get(&words)
            .is_some_and(|names| names.len() > 1)
        {
            return None;
        }
        (!(procedure && is_spoken_builtin(&spoken))).then_some(spoken)
    }

    pub(super) fn say_value_name(&self, name: &str) -> String {
        self.value_word(name, false, false)
            .unwrap_or_else(|| quoted(name))
    }

    pub(super) fn say_proc(&self, name: &str) -> String {
        if name == "main" {
            return quoted(name);
        }
        if is_reserved(name) {
            return spoken_builtin(name);
        }
        self.value_word(name, false, true)
            .unwrap_or_else(|| quoted(name))
    }

    pub(super) fn say_const(&self, name: &str) -> String {
        self.value_word(name, true, false)
            .unwrap_or_else(|| quoted(name))
    }

    pub(super) fn say_option(&self, kind: &str, option: &str) -> String {
        if kind == IO_ERROR
            && let Some(spoken) = io_option_spoken(option)
        {
            return spoken.to_string();
        }
        let words = words_of(option);
        let spoken = words.join(" ");
        let owners = self.defs.option_owners.get(option).map_or(0, Vec::len);
        let sharing = self.value_names.get(&words).map_or(0, |names| names.len());
        let clear = accepts(&words, false)
            && maps_back(&words, true) == option
            && owners == 1
            && sharing == 1
            && !is_io_option_spoken(&spoken);
        if clear {
            spoken
        } else {
            quoted(&format!("{kind}.{option}"))
        }
    }

    fn kind_word(&self, name: &str) -> Option<String> {
        let words = words_of(name);
        let plural = plural_words(&words);
        let one = |count: Option<usize>| count == Some(1);
        let clear = accepts(&words, false)
            && crate::names::name_problem(&words).is_none()
            && !words.iter().any(|word| {
                KIND_WORDS.contains(&word.as_str()) || KIND_SPLITTING_WORDS.contains(&word.as_str())
            })
            && !is_io_option_spoken(&words.join(" "))
            && maps_back(&words, true) == name
            && one(self.kind_names.get(&words).map(|kinds| kinds.len()))
            && !is_kind_word(&words[0])
            && one(self.kind_plurals.get(&plural).map(|kinds| kinds.len()))
            && !is_base_plural(&plural);
        clear.then(|| words.join(" "))
    }

    pub(super) fn kind_of(&self, ty: &Typed) -> String {
        ty.as_ref()
            .map_or_else(|| UNKNOWN_KIND.to_string(), |ty| self.kind(ty))
    }

    pub(super) fn kind(&self, ty: &Ty) -> String {
        match ty.name.as_str() {
            INT => "number".into(),
            FLOAT => "decimal".into(),
            STRING => "text".into(),
            BOOL => "true or false".into(),
            UNIT => "nothing".into(),
            IO_ERROR => "io error".into(),
            LIST => format!("list of {}", self.plural_of(&ty.arg(0))),
            OPTION => format!("optional {}", self.inner_kind(&ty.arg(0))),
            RESULT => format!(
                "{} or failure of {}",
                self.inner_kind(&ty.arg(0)),
                self.inner_kind(&ty.arg(1))
            ),
            name => self.kind_word(name).unwrap_or_else(|| quoted(name)),
        }
    }

    fn inner_kind(&self, ty: &Typed) -> String {
        let kind = self.kind_of(ty);
        if ty.as_ref().is_some_and(Ty::is_result) {
            format!("({kind})")
        } else {
            kind
        }
    }

    fn plural_of(&self, ty: &Typed) -> String {
        ty.as_ref()
            .map_or_else(|| UNKNOWN_KIND.to_string(), |ty| self.plural(ty))
    }

    fn plural(&self, ty: &Ty) -> String {
        match ty.name.as_str() {
            INT => "numbers".into(),
            FLOAT => "decimals".into(),
            STRING => "texts".into(),
            BOOL => "true or false values".into(),
            UNIT => "nothing values".into(),
            IO_ERROR => "io errors".into(),
            LIST => format!("lists of {}", self.plural_of(&ty.arg(0))),
            OPTION => format!("optional {}", self.plural_of(&ty.arg(0))),
            RESULT => format!("({})", self.kind(ty)),
            name => match self.kind_word(name) {
                Some(word) => plural_words(&word.split(' ').map(String::from).collect::<Vec<_>>()),
                None => format!("{} values", quoted(name)),
            },
        }
    }
}
