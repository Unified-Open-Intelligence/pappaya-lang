use crate::names::{
    KIND_WORDS, LIMIT_WORDS, STATEMENT_HEADS, is_reserved, is_strict_keyword, number_word,
};

use super::builtins::{is_builtin_type, is_reserved as is_reserved_builtin};

const BASE_PLURALS: &[&str] = &["numbers", "decimals", "texts", "io errors"];

pub(super) fn words_of(name: &str) -> Vec<String> {
    name.split('_').flat_map(chunk_words).collect()
}

fn chunk_words(chunk: &str) -> Vec<String> {
    let chars: Vec<char> = chunk.chars().collect();
    let mut words = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        match word_end(&chars, at) {
            Some(end) => {
                words.push(chars[at..end].iter().collect::<String>().to_lowercase());
                at = end;
            }
            None => at += 1,
        }
    }
    words
}

fn word_end(chars: &[char], at: usize) -> Option<usize> {
    lower_word_end(chars, at).or_else(|| capitals_end(chars, at))
}

fn is_lower_or_digit(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit()
}

fn run_end(chars: &[char], from: usize, keep: impl Fn(char) -> bool) -> usize {
    chars[from..]
        .iter()
        .position(|&c| !keep(c))
        .map_or(chars.len(), |offset| from + offset)
}

fn lower_word_end(chars: &[char], at: usize) -> Option<usize> {
    let start = if chars[at].is_ascii_uppercase() {
        at + 1
    } else {
        at
    };
    let end = run_end(chars, start.min(chars.len()), is_lower_or_digit);
    (end > start).then_some(end)
}

fn capitals_end(chars: &[char], at: usize) -> Option<usize> {
    let end = run_end(chars, at, |c| c.is_ascii_uppercase());
    if end == at {
        return None;
    }
    let lower_follows = chars.get(end).is_some_and(char::is_ascii_lowercase);
    match (lower_follows, end - at) {
        (false, _) => Some(end),
        (true, 1) => None,
        (true, _) => Some(end - 1),
    }
}

fn is_plain_word(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase()) && chars.all(is_lower_or_digit)
}

pub(super) fn accepts(words: &[String], procedure: bool) -> bool {
    if words.is_empty() || !words.iter().all(|word| is_plain_word(word)) {
        return false;
    }
    let refused = |word: &String| {
        is_reserved(word) || number_word(word).is_some() || LIMIT_WORDS.contains(&word.as_str())
    };
    if words.iter().any(refused) {
        return false;
    }
    !(procedure && STATEMENT_HEADS.contains(&words[0].as_str()))
}

pub(super) fn maps_back(words: &[String], upper: bool) -> String {
    let mapped = if upper {
        words.iter().map(|word| capitalised(word)).collect()
    } else {
        words.join("_")
    };
    let taken = is_strict_keyword(&mapped)
        || is_reserved(&mapped)
        || mapped == "main"
        || is_reserved_builtin(&mapped)
        || is_builtin_type(&mapped);
    if taken { mapped + "_" } else { mapped }
}

fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

pub(super) fn plural_words(words: &[String]) -> String {
    let Some((last, before)) = words.split_last() else {
        return String::new();
    };
    let mut all: Vec<String> = before.to_vec();
    all.push(plural_word(last));
    all.join(" ")
}

fn plural_word(word: &str) -> String {
    let ends_hissing = ["s", "x", "z", "ch", "sh"]
        .iter()
        .any(|end| word.ends_with(end));
    let consonant_y = word.len() >= 2
        && word.ends_with('y')
        && !word[..word.len() - 1].ends_with(['a', 'e', 'i', 'o', 'u']);
    if ends_hissing {
        format!("{word}es")
    } else if consonant_y {
        format!("{}ies", &word[..word.len() - 1])
    } else {
        format!("{word}s")
    }
}

pub(super) fn is_kind_word(word: &str) -> bool {
    KIND_WORDS.contains(&word)
}

pub(super) fn is_base_plural(plural: &str) -> bool {
    BASE_PLURALS.contains(&plural)
}

pub(super) fn quoted(name: &str) -> String {
    format!("'{name}'")
}

pub(super) fn join(parts: &[String], last: &str) -> String {
    match parts.split_last() {
        None => String::new(),
        Some((only, [])) => only.clone(),
        Some((final_part, rest)) => format!("{} {last} {final_part}", rest.join(", ")),
    }
}

pub(super) fn upper_first(text: &str) -> String {
    change_first(text, |c| c.to_uppercase().collect())
}

pub(super) fn lower_first(text: &str) -> String {
    change_first(text, |c| c.to_lowercase().collect())
}

fn change_first(text: &str, change: impl Fn(char) -> String) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if first.is_alphabetic() => change(first) + chars.as_str(),
        _ => text.to_string(),
    }
}

pub(super) fn float_text(value: f64) -> String {
    let text = format!("{value}");
    if text.contains('.') || !value.is_finite() {
        text
    } else {
        text + ".0"
    }
}

pub(super) fn text_literal(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}
