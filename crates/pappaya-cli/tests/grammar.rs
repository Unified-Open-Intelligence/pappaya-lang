mod command;
mod every_program;
mod programs;
mod root;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use every_program::programs_ending_in;
use pappaya_check::builtin_function_names;
use pappaya_check::builtin_type_names;
use pappaya_check::check;
use pappaya_check::resolved::{Handle, IO_ERROR};
use pappaya_syntax::ast::{NONE, Wrapper};
use pappaya_syntax::lexer::{KEYWORDS, RESERVED_FOR_EFFECTS, Tok, Token, lex, lines};
use pappaya_syntax::parse;
use regex::Regex;
use root::repo_root;
use serde_json::Value;

const EXTENSION: &str = "editors/vscode";
const STRICT_GRAMMAR: &str = "syntaxes/pappaya.tmLanguage.json";
const ENGLISH_GRAMMAR: &str = "syntaxes/pappaya-english.tmLanguage.json";
const EVERY_TOKEN: &str = "struct enum let var return if else while for in match inout sink \
     true false and or not function name Name _ 1 1.5 \"text\\n\" { } ( ) [ ] , ; : . => -> ? = == != < <= > >= + - * / %";

const TOUCHING_TOKENS: &str = "struct\nPoint {\n    x: Int,\n}\n\nfunction\nmain(out: Stdout) -> Int {\n    let p = Point { x: 1 };\n    let y = 2;\n    if p.\n        x == 1and y == 2 {\n        print(out, \"both\");\n    }\n    let z = 2.5;\n    if p.x == 3or z == 2.5or false {\n        print(out, \"either\");\n    }\n    if z == 2.5and not false {\n        return 1;\n    }\n    let c = Hue. Red;\n    let w = -0.25;\n    if p. x == 1 and p.\tx == 1 {\n        return 2;\n    }\n    return 0;\n}\n\nenum Hue {\n    Red,\n}\n";

const UNLEXED_PROGRAMS: [&str; 17] = [
    "backslash-at-line-end.papx",
    "block-comment.papx",
    "carriage-return-in-string.papx",
    "comment-after-code.papx",
    "comment-end.papx",
    "comment-line.papx",
    "first-error-wins.papx",
    "float-too-big.papx",
    "int-too-big.papx",
    "no-break-space.papx",
    "non-ascii-name.papx",
    "reserved-cancellable.papx",
    "reserved-once.papx",
    "too-many-brackets.papx",
    "unknown-character.papx",
    "unknown-escape.papx",
    "unterminated-string.papx",
];
const NOTE_MARKER: &str = "invalid.illegal.note-marker.pappaya";
const STRICT_ERRORS: &str = "let a = once; let b = cancellable; let c = \"\\q\"; // note\n/* note";
const ENGLISH_ERRORS: &str = "Say \"\\q\".\n";

fn json(path: &str) -> Value {
    let grammar_path = repo_root().join(EXTENSION).join(path);
    let text = fs::read_to_string(&grammar_path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", grammar_path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("{}: {error}", grammar_path.display()))
}

const NAME_CHARACTERS: &str = "[A-Za-z0-9_]";
const NOT_AFTER_A_NAME_CHARACTER: &str = "(?<![A-Za-z0-9_])";
const NOT_BEFORE_A_NAME_CHARACTER: &str = "(?![A-Za-z0-9_])";

struct Pattern {
    regex: Regex,
    after_no_name_character: bool,
}

struct Hit {
    groups: Vec<Option<(usize, usize)>>,
}

impl Hit {
    fn start(&self) -> usize {
        self.whole().0
    }

    fn end(&self) -> usize {
        self.whole().1
    }

    fn whole(&self) -> (usize, usize) {
        self.groups[0].expect("the whole match")
    }
}

enum Rule {
    Match {
        regex: Pattern,
        name: Option<String>,
        captures: Vec<(usize, String)>,
    },
    Region {
        begin: Pattern,
        end: Pattern,
        name: Option<String>,
        begin_captures: Vec<(usize, String)>,
        end_captures: Vec<(usize, String)>,
        patterns: Vec<Rule>,
    },
}

struct Grammar {
    patterns: Vec<Rule>,
}

fn compiled(regex: &str) -> Pattern {
    let (after_no_name_character, regex) = match regex.strip_prefix(NOT_AFTER_A_NAME_CHARACTER) {
        Some(rest) => (true, rest),
        None => (false, regex),
    };
    let (before_no_name_character, regex) = match regex.strip_suffix(NOT_BEFORE_A_NAME_CHARACTER) {
        Some(rest) => (true, rest),
        None => (false, regex),
    };
    let after = if before_no_name_character {
        format!(
            "(?:[^{}]|$)",
            &NAME_CHARACTERS[1..NAME_CHARACTERS.len() - 1]
        )
    } else {
        String::new()
    };
    let regex = Regex::new(&format!("(?:{regex})(){after}")).unwrap_or_else(|error| {
        panic!("the grammar must stay in the regex subset both engines share: {error}")
    });
    Pattern {
        regex,
        after_no_name_character,
    }
}

fn name_character(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn find(pattern: &Pattern, line: &str, at: usize) -> Option<Hit> {
    let mut from = at;
    loop {
        let found = pattern.regex.captures_at(line, from)?;
        let whole = found.get(0).expect("the whole match");
        if pattern.after_no_name_character
            && line[..whole.start()]
                .chars()
                .next_back()
                .is_some_and(name_character)
        {
            from = whole.start()
                + line[whole.start()..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
            if from > line.len() {
                return None;
            }
            continue;
        }
        let marker = found.len() - 1;
        let end = found.get(marker).expect("the end marker").start();
        let mut groups: Vec<Option<(usize, usize)>> = (0..marker)
            .map(|group| found.get(group).map(|part| (part.start(), part.end())))
            .collect();
        groups[0] = Some((whole.start(), end));
        return Some(Hit { groups });
    }
}

fn named(rule: &Value, key: &str) -> Option<String> {
    rule.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn captures(rule: &Value, key: &str) -> Vec<(usize, String)> {
    rule.get(key)
        .and_then(Value::as_object)
        .map(|captures| {
            captures
                .iter()
                .map(|(group, capture)| {
                    (
                        group.parse().expect("a capture group number"),
                        named(capture, "name").expect("a capture with a name"),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn rules(patterns: &Value, repository: &Value) -> Vec<Rule> {
    let mut found = Vec::new();
    for pattern in patterns.as_array().expect("a pattern list") {
        rule(pattern, repository, &mut found);
    }
    found
}

fn rule(pattern: &Value, repository: &Value, found: &mut Vec<Rule>) {
    if let Some(reference) = pattern.get("include").and_then(Value::as_str) {
        let key = reference
            .strip_prefix('#')
            .expect("only repository includes");
        let entry = &repository[key];
        assert!(!entry.is_null(), "unknown repository entry {key}");
        return rule(entry, repository, found);
    }
    if let Some(regex) = pattern.get("match").and_then(Value::as_str) {
        found.push(Rule::Match {
            regex: compiled(regex),
            name: named(pattern, "name"),
            captures: captures(pattern, "captures"),
        });
    } else if let Some(begin) = pattern.get("begin").and_then(Value::as_str) {
        found.push(Rule::Region {
            begin: compiled(begin),
            end: compiled(pattern["end"].as_str().expect("a region's end")),
            name: named(pattern, "name"),
            begin_captures: captures(pattern, "beginCaptures"),
            end_captures: captures(pattern, "endCaptures"),
            patterns: pattern
                .get("patterns")
                .map(|inner| rules(inner, repository))
                .unwrap_or_default(),
        });
    } else {
        for inner in pattern["patterns"].as_array().expect("a pattern list") {
            rule(inner, repository, found);
        }
    }
}

fn grammar_of(grammar: &Value) -> Grammar {
    Grammar {
        patterns: rules(&grammar["patterns"], &grammar["repository"]),
    }
}

fn grammar(path: &str) -> Grammar {
    grammar_of(&json(path))
}

fn editor_lines(source: &str) -> Vec<(usize, &str)> {
    let mut lines = Vec::new();
    let mut start = 0;
    let bytes = source.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\n' => {
                lines.push((start, &source[start..at]));
                start = at + 1;
            }
            b'\r' => {
                lines.push((start, &source[start..at]));
                if bytes.get(at + 1) == Some(&b'\n') {
                    at += 1;
                }
                start = at + 1;
            }
            _ => {}
        }
        at += 1;
    }
    lines.push((start, &source[start..]));
    lines
}

fn editor_place(source: &str, line: u32, col: u32) -> (usize, usize) {
    let index = line as usize - 1;
    let text = editor_lines(source)[index].1;
    (index, byte_at(text, col).min(text.len()))
}

fn scopes_by_line(grammar: &Grammar, source: &str) -> Vec<Vec<Vec<String>>> {
    let mut open: Vec<&Rule> = Vec::new();
    editor_lines(source)
        .into_iter()
        .map(|(_, line)| scopes_of_line(grammar, line, &mut open))
        .collect()
}

fn names_of(open: &[&Rule]) -> Vec<String> {
    open.iter()
        .filter_map(|rule| match rule {
            Rule::Region { name, .. } => name.clone(),
            Rule::Match { .. } => None,
        })
        .collect()
}

fn paint(scopes: &mut [Vec<String>], from: usize, to: usize, names: &[String]) {
    for scope in scopes.iter_mut().take(to).skip(from) {
        scope.extend(names.iter().cloned());
    }
}

fn paint_captures(scopes: &mut [Vec<String>], found: &Hit, captures: &[(usize, String)]) {
    for (group, name) in captures {
        if let Some(Some((from, to))) = found.groups.get(*group) {
            paint(scopes, *from, *to, std::slice::from_ref(name));
        }
    }
}

fn first_match<'g>(rules: &'g [Rule], line: &str, at: usize) -> Option<(&'g Rule, Hit)> {
    let mut best: Option<(&Rule, Hit)> = None;
    for rule in rules {
        let pattern = match rule {
            Rule::Match { regex, .. } => regex,
            Rule::Region { begin, .. } => begin,
        };
        if let Some(found) = find(pattern, line, at)
            && best
                .as_ref()
                .is_none_or(|(_, earlier)| found.start() < earlier.start())
        {
            best = Some((rule, found));
        }
    }
    best
}

fn scopes_of_line<'g>(
    grammar: &'g Grammar,
    line: &str,
    open: &mut Vec<&'g Rule>,
) -> Vec<Vec<String>> {
    let mut scopes: Vec<Vec<String>> = vec![Vec::new(); line.len() + 1];
    let mut at = 0;
    while at <= line.len() {
        let (patterns, end, end_captures) = match open.last() {
            Some(Rule::Region {
                patterns,
                end,
                end_captures,
                ..
            }) => (patterns.as_slice(), Some(end), end_captures.as_slice()),
            _ => (grammar.patterns.as_slice(), None, &[][..]),
        };
        let candidate = first_match(patterns, line, at);
        let ending = end.and_then(|end| find(end, line, at));
        let names = names_of(open);
        if let Some(ending) = ending
            && candidate
                .as_ref()
                .is_none_or(|(_, found)| ending.start() <= found.start())
        {
            paint(&mut scopes, at, ending.end(), &names);
            paint_captures(&mut scopes, &ending, end_captures);
            open.pop();
            at = ending.end();
            continue;
        }
        let Some((rule, found)) = candidate else {
            paint(&mut scopes, at, line.len() + 1, &names);
            break;
        };
        let (start, end) = found.whole();
        paint(&mut scopes, at, end, &names);
        match rule {
            Rule::Match { name, captures, .. } => {
                paint(&mut scopes, start, end, name.as_slice());
                paint_captures(&mut scopes, &found, captures);
                at = end.max(at + 1);
            }
            Rule::Region {
                name,
                begin_captures,
                ..
            } => {
                paint(&mut scopes, start, end, name.as_slice());
                paint_captures(&mut scopes, &found, begin_captures);
                open.push(rule);
                at = end;
            }
        }
    }
    scopes
}

fn family(token: &Tok) -> Option<&'static [&'static str]> {
    Some(match token {
        Tok::Function | Tok::Struct | Tok::Enum | Tok::Let | Tok::Var => &["storage.type"],
        Tok::Return | Tok::If | Tok::Else | Tok::While | Tok::For | Tok::In | Tok::Match => {
            &["keyword.control"]
        }
        Tok::Inout | Tok::Sink => &["storage.modifier.mode"],
        Tok::And | Tok::Or | Tok::Not => &["keyword.operator.logical"],
        Tok::True | Tok::False => &["constant.language.boolean"],
        Tok::Ident(_) | Tok::Eof => return None,
        Tok::Underscore => &["variable.language.wildcard"],
        Tok::Int(_) | Tok::Float(_) => &["constant.numeric"],
        Tok::Str(_) => &["string.quoted.double"],
        Tok::LBrace
        | Tok::RBrace
        | Tok::LParen
        | Tok::RParen
        | Tok::LBracket
        | Tok::RBracket
        | Tok::Comma
        | Tok::Semi
        | Tok::Colon
        | Tok::Dot => &["punctuation"],
        Tok::FatArrow | Tok::Arrow => &["keyword.operator.arrow"],
        Tok::Question => &["keyword.operator.try"],
        Tok::Assign => &["keyword.operator.assignment"],
        Tok::EqEq | Tok::NotEq | Tok::Lt | Tok::Le | Tok::Gt | Tok::Ge => {
            &["keyword.operator.comparison"]
        }
        Tok::Plus | Tok::Minus | Tok::Star | Tok::Slash | Tok::Percent => {
            &["keyword.operator.arithmetic"]
        }
    })
}

fn all_capitals(name: &str) -> bool {
    name.len() > 1
        && !name.ends_with('_')
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

fn capitalised_name_scope(name: &str) -> &'static str {
    if builtin_type_names().any(|builtin| builtin == name) {
        "support.type.builtin"
    } else if Handle::named(name).is_some() {
        "support.type.handle"
    } else if name == IO_ERROR {
        "support.type.builtin.choice"
    } else if name == NONE || Wrapper::ALL.map(Wrapper::name).contains(&name) {
        "support.constant.option"
    } else if all_capitals(name) {
        "constant.other"
    } else {
        "entity.name.type"
    }
}

fn called(rest_of_line: &str) -> bool {
    rest_of_line
        .trim_start_matches([' ', '\t', '\r'])
        .starts_with('(')
}

fn name_scope(previous: Option<&Tok>, name: &str, rest_of_line: &str) -> &'static str {
    let capitalised = name.starts_with(|c: char| c.is_ascii_uppercase());
    match (previous, capitalised) {
        (Some(Tok::Function), false) => "entity.name.function.definition",
        (Some(Tok::Dot), true) => "entity.name.type.option",
        (Some(Tok::Dot), false) => "variable.other.member",
        (Some(Tok::Struct), true) => "entity.name.type.record",
        (Some(Tok::Enum), true) => "entity.name.type.choice",
        (Some(Tok::Let), true) => "constant.other.definition",
        (_, true) => capitalised_name_scope(name),
        (_, false) if called(rest_of_line) => {
            if builtin_function_names().any(|builtin| builtin == name) {
                "support.function.builtin"
            } else {
                "entity.name.function.call"
            }
        }
        (_, false) => "variable.other",
    }
}

fn byte_at(line: &str, col: u32) -> usize {
    line.char_indices()
        .nth(col as usize - 1)
        .map_or(line.len(), |(at, _)| at)
}

fn name_mismatch(
    scopes: &[Vec<String>],
    line: &str,
    at: usize,
    name: &str,
    previous: Option<&Token>,
) -> Option<String> {
    let wanted = format!(
        "{}.pappaya",
        name_scope(
            previous.map(|token| &token.tok),
            name,
            &line[at + name.len()..]
        )
    );
    scopes[at..at + name.len()]
        .iter()
        .find(|given| given.as_slice() != std::slice::from_ref(&wanted))
        .map(|given| format!("name {name:?} got {given:?}, wanted exactly [{wanted:?}]"))
}

fn first_unexpected<'s>(
    scopes: &'s [Vec<Vec<String>>],
    (line, at): (usize, usize),
    (end_line, end): (usize, usize),
    expected: &[&str],
) -> Option<(usize, usize, &'s Vec<String>)> {
    (line..=end_line)
        .flat_map(|on| {
            let from = if on == line { at } else { 0 };
            let to = if on == end_line {
                end
            } else {
                scopes[on].len()
            };
            scopes[on][from..to].iter().map(move |given| (on, given))
        })
        .enumerate()
        .find(|(_, (_, given))| {
            !given
                .iter()
                .any(|scope| expected.iter().any(|family| scope.starts_with(family)))
        })
        .map(|(byte, (on, given))| (byte, on, given))
}

fn mismatches(grammar: &Grammar, source: &str, label: &str) -> Option<Vec<String>> {
    let tokens = lex(source).ok()?;
    let scopes = scopes_by_line(grammar, source);
    let lines: Vec<&str> = editor_lines(source)
        .into_iter()
        .map(|(_, line)| line)
        .collect();
    let mut problems = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let (line, start) = editor_place(source, token.span.line, token.span.col);
        if let Tok::Ident(name) = &token.tok {
            let at = start;
            let previous = index
                .checked_sub(1)
                .map(|before| &tokens[before])
                .filter(|before| {
                    editor_place(source, before.span.end_line, before.span.end_col).0 == line
                });
            if let Some(problem) = name_mismatch(&scopes[line], lines[line], at, name, previous) {
                problems.push(format!(
                    "{label}:{}:{}: {problem}",
                    token.span.line, token.span.col
                ));
            }
            continue;
        }
        let Some(expected) = family(&token.tok) else {
            continue;
        };
        let mut at = start;
        if matches!(token.tok, Tok::Int(_) | Tok::Float(_)) && lines[line][at..].starts_with('-') {
            let sign = &scopes[line][at];
            if !sign
                .iter()
                .any(|scope| scope.starts_with("keyword.operator.arithmetic"))
            {
                problems.push(format!(
                    "{label}:{}:{}: the sign of {} got {sign:?}, wanted keyword.operator.arithmetic",
                    token.span.line,
                    token.span.col,
                    token.tok.describe()
                ));
            }
            at += 1;
        }
        let end = editor_place(source, token.span.end_line, token.span.end_col);
        if let Some((byte, on, given)) = first_unexpected(&scopes, (line, at), end, expected) {
            problems.push(format!(
                "{label}:{}:{}: byte {byte} of {}, on editor line {}, got {given:?}, wanted one of {expected:?}",
                token.span.line,
                token.span.col,
                token.tok.describe(),
                on + 1
            ));
        }
    }
    Some(problems)
}

#[test]
fn every_token_the_lexer_reads_gets_a_scope_of_its_kind() {
    let grammar = grammar(STRICT_GRAMMAR);
    let mut problems = mismatches(&grammar, EVERY_TOKEN, "every-token").expect("every token lexes");
    let mut unlexed = BTreeSet::new();
    let programs = programs_ending_in("papx");
    assert!(
        programs.len() > 250,
        "only {} programs found",
        programs.len()
    );
    for path in programs {
        let source = fs::read_to_string(&path).expect("readable program");
        match mismatches(&grammar, &source, &path.display().to_string()) {
            Some(found) => problems.extend(found),
            None => {
                unlexed.insert(
                    path.file_name()
                        .expect("a file name")
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(
        unlexed,
        words(UNLEXED_PROGRAMS),
        "programs with no tokens to compare"
    );
    for (document, claim) in [
        (
            "docs/guide/13-building-and-running.md",
            "The {} strict programs that the lexer itself refuses",
        ),
        (
            "crates/pappaya-cli/tests/README.md",
            "The {} strict programs the lexer refuses",
        ),
    ] {
        let text = fs::read_to_string(repo_root().join(document)).expect("readable document");
        let claim = claim.replace("{}", &UNLEXED_PROGRAMS.len().to_string());
        assert!(text.contains(&claim), "{document} must say: {claim}");
    }
}

#[test]
fn the_token_sample_holds_every_kind_of_token() {
    let kinds: BTreeSet<String> = lex(EVERY_TOKEN)
        .expect("the sample lexes")
        .iter()
        .map(|token| format!("{:?}", std::mem::discriminant(&token.tok)))
        .collect();
    let keywords = KEYWORDS.len();
    let punctuation = 25;
    let names_and_literals = 5;
    let end = 1;
    assert_eq!(
        kinds.len(),
        keywords + punctuation + names_and_literals + end
    );
}

fn alternatives(path: &str, entry: &str, index: Option<usize>) -> BTreeSet<String> {
    let grammar = json(path);
    let rule = match index {
        Some(index) => &grammar["repository"][entry]["patterns"][index],
        None => &grammar["repository"][entry],
    };
    let regex = rule["match"].as_str().expect("a match rule");
    let open = regex.find('(').expect("a word list") + 1;
    let close = open + regex[open..].find(')').expect("a closed word list");
    regex[open..close].split('|').map(str::to_owned).collect()
}

fn words(words: impl IntoIterator<Item = impl Into<String>>) -> BTreeSet<String> {
    words.into_iter().map(Into::into).collect()
}

fn keywords_and_reserved_words() -> BTreeSet<String> {
    let mut expected = words(KEYWORDS.iter().map(|(word, _)| *word));
    expected.extend(words(RESERVED_FOR_EFFECTS));
    expected
}

#[test]
fn the_grammar_knows_exactly_the_lexers_keywords_and_reserved_words() {
    let in_grammar: BTreeSet<String> = (0..5)
        .flat_map(|index| alternatives(STRICT_GRAMMAR, "keyword", Some(index)))
        .collect();
    assert_eq!(in_grammar, words(KEYWORDS.iter().map(|(word, _)| *word)));
    assert_eq!(
        alternatives(STRICT_GRAMMAR, "keyword", Some(5)),
        words(RESERVED_FOR_EFFECTS)
    );
}

#[test]
fn every_keyword_and_reserved_word_after_function_is_an_error() {
    let grammar = json(STRICT_GRAMMAR);
    let regex = grammar["repository"]["definition"]["patterns"][0]["match"]
        .as_str()
        .expect("a match rule");
    let open = regex.find("[ \\t]+(").expect("a word list after function") + 7;
    let close = open + regex[open..].find(')').expect("a closed word list");
    let listed: BTreeSet<String> = regex[open..close].split('|').map(str::to_owned).collect();
    assert_eq!(listed, keywords_and_reserved_words());
}

#[test]
fn the_english_grammar_refuses_exactly_the_lexers_keywords_and_reserved_words_in_quotes() {
    let grammar = json(ENGLISH_GRAMMAR);
    let regex = grammar["repository"]["quoted-name"]["patterns"][0]["match"]
        .as_str()
        .expect("a match rule");
    let list = regex
        .strip_prefix("'(?:")
        .and_then(|rest| rest.strip_suffix(")'"))
        .expect("a quoted word list");
    let listed: BTreeSet<String> = list.split('|').map(str::to_owned).collect();
    assert_eq!(listed, keywords_and_reserved_words());
}

#[test]
fn the_grammar_knows_exactly_the_checkers_built_in_names() {
    assert_eq!(
        alternatives(STRICT_GRAMMAR, "builtin-function", None),
        words(builtin_function_names())
    );
    assert_eq!(
        alternatives(STRICT_GRAMMAR, "name", Some(0)),
        words(builtin_type_names())
    );
    assert_eq!(
        alternatives(STRICT_GRAMMAR, "name", Some(1)),
        words(Handle::ALL.map(Handle::name))
    );
    assert_eq!(
        alternatives(STRICT_GRAMMAR, "name", Some(2)),
        words([IO_ERROR])
    );
    assert_eq!(
        alternatives(STRICT_GRAMMAR, "name", Some(3)),
        words(Wrapper::ALL.map(Wrapper::name).into_iter().chain([NONE]))
    );
}

fn scope_names(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (key, inner) in fields {
                if key == "name"
                    && let Some(name) = inner.as_str()
                {
                    found.push(name.to_owned());
                }
                scope_names(inner, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| scope_names(item, found)),
        _ => {}
    }
}

#[test]
fn nothing_is_coloured_or_configured_as_a_comment() {
    for path in [STRICT_GRAMMAR, ENGLISH_GRAMMAR] {
        let mut names = Vec::new();
        scope_names(&json(path), &mut names);
        assert!(names.len() > 10, "{path} has too few scopes");
        let comments: Vec<&String> = names
            .iter()
            .filter(|name| name.contains("comment"))
            .collect();
        assert!(
            comments.is_empty(),
            "{path} has comment scopes: {comments:?}"
        );
    }
    for path in [
        "language-configuration.json",
        "language-configuration-english.json",
    ] {
        assert!(
            json(path).get("comments").is_none(),
            "{path} declares comments"
        );
    }
}

#[test]
fn a_note_marker_is_marked_as_an_error_to_the_end_of_the_line() {
    let grammar = grammar(STRICT_GRAMMAR);
    for marker in ["//", "/*"] {
        let line = format!("let a = 1; {marker} note");
        let scopes = scopes_by_line(&grammar, &line);
        for (at, scope) in scopes[0][..line.len()].iter().enumerate().skip(11) {
            assert!(
                scope.contains(&NOTE_MARKER.to_owned()),
                "{line:?} at {at}: {scope:?}"
            );
        }
    }
    painted(STRICT_GRAMMAR, "let a = 1; */ note", "*/", NOTE_MARKER);
    painted(
        STRICT_GRAMMAR,
        "let s = \"*/\";",
        "*/",
        "string.quoted.double.pappaya",
    );
}

const TEXTMATE_ROOTS: [&str; 11] = [
    "constant",
    "entity",
    "invalid",
    "keyword",
    "markup",
    "meta",
    "punctuation",
    "storage",
    "string",
    "support",
    "variable",
];

fn rule_scope_names(path: &str) -> BTreeSet<String> {
    let grammar = json(path);
    let mut names = Vec::new();
    scope_names(&grammar["patterns"], &mut names);
    scope_names(&grammar["repository"], &mut names);
    names.into_iter().collect()
}

#[test]
fn every_scope_name_starts_from_a_standard_textmate_root_and_ends_in_its_language() {
    for (path, language) in [
        (STRICT_GRAMMAR, "pappaya"),
        (ENGLISH_GRAMMAR, "pappaya-english"),
    ] {
        for name in rule_scope_names(path) {
            let parts: Vec<&str> = name.split('.').collect();
            assert!(
                TEXTMATE_ROOTS.contains(&parts[0]),
                "{path}: {name} does not start from a standard TextMate root"
            );
            assert!(parts.len() >= 3, "{path}: {name} is too general");
            assert_eq!(
                parts.last(),
                Some(&language),
                "{path}: {name} must end in .{language}"
            );
        }
    }
}

fn scopes_reached(grammar: &Grammar, sources: &[String]) -> BTreeSet<String> {
    sources
        .iter()
        .flat_map(|source| scopes_by_line(grammar, source))
        .flatten()
        .flatten()
        .collect()
}

fn unreached(path: &str, mut sources: Vec<String>, extension: &str) -> Vec<String> {
    for program in programs_ending_in(extension) {
        sources.push(fs::read_to_string(program).expect("readable program"));
    }
    let reached = scopes_reached(&grammar(path), &sources);
    rule_scope_names(path)
        .into_iter()
        .filter(|name| !reached.contains(name))
        .collect()
}

#[test]
fn every_scope_in_the_strict_grammar_is_reached_by_some_source() {
    let samples = vec![EVERY_TOKEN.to_owned(), STRICT_ERRORS.to_owned()];
    let missing = unreached(STRICT_GRAMMAR, samples, "papx");
    assert!(missing.is_empty(), "no source reaches {missing:?}");
}

#[test]
fn every_scope_in_the_english_grammar_is_reached_by_some_source() {
    let missing = unreached(ENGLISH_GRAMMAR, vec![ENGLISH_ERRORS.to_owned()], "pap");
    assert!(missing.is_empty(), "no source reaches {missing:?}");
}

struct Registration {
    id: &'static str,
    extension: &'static str,
    configuration: &'static str,
    scope: &'static str,
    grammar: &'static str,
}

const REGISTRATIONS: [Registration; 2] = [
    Registration {
        id: "pappaya",
        extension: ".papx",
        configuration: "./language-configuration.json",
        scope: "source.pappaya",
        grammar: "./syntaxes/pappaya.tmLanguage.json",
    },
    Registration {
        id: "pappaya-english",
        extension: ".pap",
        configuration: "./language-configuration-english.json",
        scope: "source.pappaya-english",
        grammar: "./syntaxes/pappaya-english.tmLanguage.json",
    },
];

#[test]
fn the_extension_registers_each_language_with_its_extension_settings_and_grammar() {
    let manifest = json("package.json");
    let languages = manifest["contributes"]["languages"]
        .as_array()
        .expect("languages");
    let grammars = manifest["contributes"]["grammars"]
        .as_array()
        .expect("grammars");
    assert_eq!(languages.len(), REGISTRATIONS.len());
    assert_eq!(grammars.len(), REGISTRATIONS.len());
    for wanted in REGISTRATIONS {
        let language = languages
            .iter()
            .find(|language| language["id"] == wanted.id)
            .unwrap_or_else(|| panic!("no language {}", wanted.id));
        assert_eq!(
            language["extensions"],
            serde_json::json!([wanted.extension]),
            "{}",
            wanted.id
        );
        assert_eq!(
            language["configuration"], wanted.configuration,
            "{}",
            wanted.id
        );
        let grammar = grammars
            .iter()
            .find(|grammar| grammar["language"] == wanted.id)
            .unwrap_or_else(|| panic!("no grammar for {}", wanted.id));
        assert_eq!(grammar["scopeName"], wanted.scope, "{}", wanted.id);
        assert_eq!(grammar["path"], wanted.grammar, "{}", wanted.id);
        let declared = json(wanted.grammar.trim_start_matches("./"));
        assert_eq!(declared["scopeName"], wanted.scope);
        assert_eq!(
            declared["fileTypes"],
            serde_json::json!([&wanted.extension[1..]])
        );
    }
}

fn scopes_at(path: &str, line: &str, word: &str) -> Vec<String> {
    let at = line
        .find(word)
        .unwrap_or_else(|| panic!("{word:?} in {line:?}"));
    let scopes = scopes_by_line(&grammar(path), line);
    let first = scopes[0][at].clone();
    for scope in &scopes[0][at..at + word.len()] {
        assert_eq!(scope, &first, "{word:?} in {line:?} is painted unevenly");
    }
    first
}

fn painted(path: &str, line: &str, word: &str, scope: &str) {
    let found = scopes_at(path, line, word);
    assert!(
        found.iter().any(|name| name == scope),
        "{word:?} in {line:?}: wanted {scope}, got {found:?}"
    );
}

#[test]
fn a_reserved_word_after_function_is_an_error_not_a_function_name() {
    painted(
        STRICT_GRAMMAR,
        "function once() {}",
        "once",
        "invalid.illegal.reserved.pappaya",
    );
    painted(
        STRICT_GRAMMAR,
        "function cancellable() {}",
        "cancellable",
        "invalid.illegal.reserved.pappaya",
    );
    painted(
        STRICT_GRAMMAR,
        "function return() {}",
        "return",
        "invalid.illegal.reserved.pappaya",
    );
}

#[test]
fn a_constant_is_painted_as_its_spelling_at_a_use_and_a_minus_before_a_number_as_an_operator() {
    let line = "let X = 1; function main() -> String { return to_string(X); }";
    let at_use = line.rfind('X').expect("the use of X");
    let scopes = scopes_by_line(&grammar(STRICT_GRAMMAR), line);
    assert!(
        scopes[0][at_use]
            .iter()
            .any(|name| name == "entity.name.type.pappaya")
    );
    painted(
        STRICT_GRAMMAR,
        "let X = 1;",
        "X",
        "constant.other.definition.pappaya",
    );
    painted(
        STRICT_GRAMMAR,
        "let TOTAL = 1;",
        "TOTAL",
        "constant.other.definition.pappaya",
    );
    painted(
        STRICT_GRAMMAR,
        "return to_string(TOTAL);",
        "TOTAL",
        "constant.other.pappaya",
    );
    for line in ["return -3;", "return - 3;"] {
        painted(
            STRICT_GRAMMAR,
            line,
            "-",
            "keyword.operator.arithmetic.pappaya",
        );
        painted(
            STRICT_GRAMMAR,
            line,
            "3",
            "constant.numeric.integer.pappaya",
        );
    }
}

#[test]
fn english_forms_are_found_after_a_full_stop_a_semicolon_and_runs_of_spaces() {
    let form = "keyword.other.form.pappaya-english";
    painted(ENGLISH_GRAMMAR, "Let the x be 1. Say the x.", "Say", form);
    painted(
        ENGLISH_GRAMMAR,
        "If the x is 1, say 1; otherwise, say 2.",
        "otherwise",
        form,
    );
    painted(
        ENGLISH_GRAMMAR,
        "For     each item in the list, say the item.",
        "For     each",
        form,
    );
    painted(
        ENGLISH_GRAMMAR,
        "Depending\ton the size:",
        "Depending\ton",
        form,
    );
}

#[test]
fn an_english_quoted_name_is_a_name_even_when_its_word_is_a_phrase() {
    let line = "Let the 'using' be 1.";
    painted(
        ENGLISH_GRAMMAR,
        line,
        "'using'",
        "variable.other.quoted.pappaya-english",
    );
    assert!(
        !scopes_at(ENGLISH_GRAMMAR, line, "'using'")
            .iter()
            .any(|name| name.starts_with("keyword"))
    );
    painted(
        ENGLISH_GRAMMAR,
        "Say the 'Size.Small'.",
        "'Size.Small'",
        "variable.other.quoted.pappaya-english",
    );
    painted(
        ENGLISH_GRAMMAR,
        "Let the 'word count' be 5.",
        "'word count'",
        "invalid.illegal.quoted-name.pappaya-english",
    );
}

fn english_heading(line: &str) -> bool {
    line.strip_prefix("# ").is_some_and(|title| {
        title.starts_with(|c: char| c.is_ascii_alphabetic())
            && title
                .split(' ')
                .all(|word| !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric()))
    })
}

fn english_step(line: &str) -> Option<usize> {
    let trimmed = line.trim_start();
    let number = trimmed.split(' ').next()?;
    let well_formed = trimmed.len() > number.len()
        && number.ends_with('.')
        && number[..number.len() - 1]
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()));
    well_formed.then_some(line.len() - trimmed.len())
}

#[test]
fn english_headings_and_steps_are_coloured_as_the_english_chapter_defines_them() {
    let grammar = grammar(ENGLISH_GRAMMAR);
    let mut problems = Vec::new();
    let mut seen = (0, 0, 0);
    for path in programs_ending_in("pap") {
        let source = fs::read_to_string(&path).expect("readable program");
        let scopes = scopes_by_line(&grammar, &source);
        for (number, (_, line)) in editor_lines(&source).into_iter().enumerate() {
            let has = |at: usize, family: &str| {
                scopes[number][at]
                    .iter()
                    .any(|scope| scope.starts_with(family))
            };
            let place = format!("{}:{}", path.display(), number + 1);
            if english_heading(line) {
                seen.0 += 1;
                if !has(2, "entity.name.section.chapter") {
                    problems.push(format!("{place}: a chapter title is not coloured"));
                }
            } else if line.trim_start().starts_with('#') || line.trim_start().starts_with("//") {
                seen.1 += 1;
                if !has(line.len() - line.trim_start().len(), "invalid.illegal") {
                    problems.push(format!(
                        "{place}: a line that is not a sentence is not marked"
                    ));
                }
            } else if let Some(at) = english_step(line) {
                seen.2 += 1;
                if !has(at, "markup.list.numbered.step") {
                    problems.push(format!("{place}: a step number is not coloured"));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(
        seen.0 > 0 && seen.1 > 0 && seen.2 > 0,
        "headings, refused lines and steps seen: {seen:?}"
    );
}

#[test]
fn every_handle_type_is_painted_in_the_handle_colour() {
    let grammar = grammar(STRICT_GRAMMAR);
    for handle in Handle::ALL.map(Handle::name) {
        let line = format!("function main(io: {handle}) {{}}");
        let at = line.find(handle).expect("the handle is in the line");
        let scopes = scopes_by_line(&grammar, &line);
        for scope in &scopes[0][at..at + handle.len()] {
            assert!(
                scope
                    .iter()
                    .any(|name| name == "support.type.handle.pappaya"),
                "{handle}: {scope:?}"
            );
        }
    }
}

#[test]
fn english_forms_are_found_after_a_spaced_step_number_and_after_a_colon() {
    let form = "keyword.other.form.pappaya-english";
    painted(ENGLISH_GRAMMAR, "1.   Say 1.", "Say", form);
    let line = "Depending on the size: if it is small, say \"S\"; if it is large, say \"L\".";
    let first_if = line.find("if").expect("an if");
    let scopes = scopes_by_line(&grammar(ENGLISH_GRAMMAR), line);
    assert!(
        scopes[0][first_if].iter().any(|name| name == form),
        "{:?}",
        scopes[0][first_if]
    );
}

#[test]
fn an_english_quoted_name_must_be_a_strict_name() {
    let name = "variable.other.quoted.pappaya-english";
    let wrong = "invalid.illegal.quoted-name.pappaya-english";
    for good in ["'_x'", "'wordCount'", "'Size.Small'"] {
        painted(ENGLISH_GRAMMAR, &format!("Say the {good}."), good, name);
    }
    for bad in ["'_'", "'a.b'", "'Size.small'"] {
        painted(ENGLISH_GRAMMAR, &format!("Say the {bad}."), bad, wrong);
    }
}

fn repainted(pointer: &str, scope: &str) -> Grammar {
    let mut grammar = json(STRICT_GRAMMAR);
    *grammar
        .pointer_mut(pointer)
        .unwrap_or_else(|| panic!("no scope at {pointer}")) = Value::from(scope);
    grammar_of(&grammar)
}

#[test]
fn a_name_painted_in_the_colour_of_another_kind_of_name_is_caught() {
    let faithful = grammar(STRICT_GRAMMAR);
    for (pointer, scope, source) in [
        (
            "/repository/name/patterns/6/name",
            "entity.name.function.call.pappaya",
            "let total = 1;",
        ),
        (
            "/repository/call/captures/1/name",
            "variable.other.pappaya",
            "main();",
        ),
        (
            "/repository/definition/patterns/1/captures/2/name",
            "variable.other.pappaya",
            "function main() {}",
        ),
        (
            "/repository/builtin-function/captures/1/name",
            "entity.name.function.call.pappaya",
            "print(out, 1);",
        ),
        (
            "/repository/member/patterns/2/captures/2/name",
            "variable.other.pappaya",
            "return a.b;",
        ),
        (
            "/repository/name/patterns/1/name",
            "entity.name.type.pappaya",
            "function main(io: Stdout) {}",
        ),
        (
            "/repository/name/patterns/3/name",
            "entity.name.type.pappaya",
            "return None;",
        ),
    ] {
        let faithful_problems = mismatches(&faithful, source, source).expect("the sample lexes");
        assert!(faithful_problems.is_empty(), "{faithful_problems:?}");
        let problems =
            mismatches(&repainted(pointer, scope), source, source).expect("the sample lexes");
        assert!(
            !problems.is_empty(),
            "{source:?} with {pointer} painted {scope} went unnoticed"
        );
    }
}

#[test]
fn a_quoted_keyword_or_reserved_word_is_not_a_strict_name() {
    let wrong = "invalid.illegal.quoted-name.pappaya-english";
    painted(ENGLISH_GRAMMAR, "Let 'if' be 1.", "'if'", wrong);
    painted(
        ENGLISH_GRAMMAR,
        "Let 'cancellable' be 1.",
        "'cancellable'",
        wrong,
    );
    for word in keywords_and_reserved_words() {
        let quoted = format!("'{word}'");
        painted(
            ENGLISH_GRAMMAR,
            &format!("Say the {quoted}."),
            &quoted,
            wrong,
        );
    }
    for good in ["'If'", "'iffy'", "'format'", "'notes'", "'Size.If'"] {
        painted(
            ENGLISH_GRAMMAR,
            &format!("Say the {good}."),
            good,
            "variable.other.quoted.pappaya-english",
        );
    }
}

#[test]
fn the_constant_form_opens_with_the_when_is_follows_its_name() {
    let form = "keyword.other.form.pappaya-english";
    painted(ENGLISH_GRAMMAR, "The tax is 3.", "The", form);
    painted(ENGLISH_GRAMMAR, "the page limit is 8.", "the", form);
    painted(ENGLISH_GRAMMAR, "Say 1. The tax is 3.", "The", form);
    painted(
        ENGLISH_GRAMMAR,
        "The program gives back number.",
        "The program gives back",
        form,
    );
    painted(
        ENGLISH_GRAMMAR,
        "The tax is 3.",
        "3",
        "constant.numeric.pappaya-english",
    );
    for line in [
        "the price plus 1.",
        "the 'TAX' plus 1.",
        "Say the tax. the price plus 1.",
    ] {
        let at = line.rfind("the").expect("a the");
        let scopes = scopes_by_line(&grammar(ENGLISH_GRAMMAR), line);
        assert!(
            !scopes[0][at].iter().any(|name| name == form),
            "{line:?}: {:?}",
            scopes[0][at]
        );
    }
}

#[test]
fn a_number_touching_a_word_and_a_name_split_from_its_defining_word_get_their_kinds_scopes() {
    let program = parse(TOUCHING_TOKENS).expect("the fixture parses");
    assert!(check(&program).is_ok(), "the fixture checks clean");
    let grammar = grammar(STRICT_GRAMMAR);
    let problems = mismatches(&grammar, TOUCHING_TOKENS, "touching").expect("the fixture lexes");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let scopes = scopes_by_line(&grammar, TOUCHING_TOKENS);
    let lines: Vec<&str> = editor_lines(TOUCHING_TOKENS)
        .into_iter()
        .map(|(_, line)| line)
        .collect();
    let scope_of = |line: usize, before: &str, word: &str| {
        let at = lines[line]
            .find(&format!("{before}{word}"))
            .expect("the word on its line")
            + before.len();
        scopes[line][at..at + word.len()]
            .iter()
            .map(|given| given.join(" "))
            .collect::<BTreeSet<String>>()
    };
    for (line, before, word, scope) in [
        (10, "", "1", "constant.numeric.integer.pappaya"),
        (10, "1", "and", "keyword.operator.logical.pappaya"),
        (14, "", "3", "constant.numeric.integer.pappaya"),
        (14, "3", "or", "keyword.operator.logical.pappaya"),
        (14, "", "2.5", "constant.numeric.float.pappaya"),
        (17, "", "2.5", "constant.numeric.float.pappaya"),
        (17, "2.5", "and", "keyword.operator.logical.pappaya"),
        (1, "", "Point", "entity.name.type.pappaya"),
        (6, "", "main", "entity.name.function.call.pappaya"),
        (10, "", "x", "variable.other.pappaya"),
        (20, "Hue. ", "Red", "entity.name.type.option.pappaya"),
        (21, "", "-", "keyword.operator.arithmetic.pappaya"),
        (21, "-", "0.25", "constant.numeric.float.pappaya"),
        (22, "p. ", "x", "variable.other.member.pappaya"),
        (22, "p.\t", "x", "variable.other.member.pappaya"),
    ] {
        assert_eq!(
            scope_of(line, before, word),
            BTreeSet::from([scope.to_string()]),
            "{word:?} on line {}",
            line + 1
        );
    }
}

fn scopes_of_word(source: &str, line: usize, word: &str) -> Vec<String> {
    let lines: Vec<&str> = editor_lines(source)
        .into_iter()
        .map(|(_, line)| line)
        .collect();
    let at = lines[line]
        .rfind(word)
        .unwrap_or_else(|| panic!("{word:?} in {source:?}"));
    let scopes = scopes_by_line(&grammar(STRICT_GRAMMAR), source);
    let first = scopes[line][at].clone();
    for scope in &scopes[line][at..at + word.len()] {
        assert_eq!(scope, &first, "{word:?} in {source:?} is painted unevenly");
    }
    first
}

const AFTER_A_DOT: [(&str, &str); 7] = [
    ("p.", ""),
    ("p. ", ""),
    ("p.\t", ""),
    ("p. \t ", ""),
    ("1. ", ""),
    ("p.", "\n    "),
    ("p. ", "\n\t"),
];

#[test]
fn a_keyword_a_reserved_word_or_a_lone_underscore_after_a_dot_keeps_its_own_scope() {
    let mut words = keywords_and_reserved_words();
    words.insert("_".to_owned());
    for word in &words {
        let alone = scopes_of_word(word, 0, word);
        assert!(
            !alone.iter().any(|scope| scope.contains("member")),
            "{word:?} alone got {alone:?}"
        );
        for (dot, newline) in AFTER_A_DOT {
            let source = format!("{dot}{newline}{word}");
            let line = usize::from(!newline.is_empty());
            assert_eq!(
                scopes_of_word(&source, line, word),
                alone,
                "{word:?} in {source:?}"
            );
            assert_eq!(
                scopes_of_word(&source, 0, "."),
                ["punctuation.accessor.pappaya"],
                "the dot in {source:?}"
            );
        }
    }
    let lexed: String = words
        .iter()
        .filter(|word| !RESERVED_FOR_EFFECTS.contains(&word.as_str()))
        .flat_map(|word| AFTER_A_DOT.map(|(dot, newline)| format!("{dot}{newline}{word}\n")))
        .collect();
    let problems =
        mismatches(&grammar(STRICT_GRAMMAR), &lexed, "after-a-dot").expect("keywords lex");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn a_name_that_only_starts_like_a_keyword_after_a_dot_is_a_member() {
    for name in [
        "once_more",
        "cancellable2",
        "if_x",
        "inout_",
        "true_",
        "_x",
        "__",
        "andor",
    ] {
        for dot in ["p.", "p. ", "p.\t"] {
            let source = format!("{dot}{name}");
            assert_eq!(
                scopes_of_word(&source, 0, name),
                ["variable.other.member.pappaya"],
                "{name:?} in {source:?}"
            );
        }
    }
}

fn word_list(list: &str) -> BTreeSet<String> {
    list.trim_start_matches('(')
        .trim_end_matches(')')
        .split('|')
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_dot_rule_gives_each_scope_exactly_the_words_the_keyword_rules_give_it() {
    let grammar = json(STRICT_GRAMMAR);
    let mut alone: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for rule in grammar["repository"]["keyword"]["patterns"]
        .as_array()
        .expect("keyword rules")
    {
        let regex = rule["match"].as_str().expect("a match rule");
        let list = regex
            .strip_suffix(NOT_BEFORE_A_NAME_CHARACTER)
            .expect("a keyword rule ends at the lexer's word end");
        alone
            .entry(rule["name"].as_str().expect("a scope").to_owned())
            .or_default()
            .extend(word_list(list));
    }
    let dot_rule = &grammar["repository"]["member"]["patterns"][0];
    let regex = dot_rule["match"].as_str().expect("a match rule");
    let lists = regex
        .strip_prefix("(\\.)[ \\t]*(?:")
        .and_then(|rest| rest.strip_suffix(NOT_BEFORE_A_NAME_CHARACTER))
        .and_then(|rest| rest.strip_suffix(')'))
        .expect("a dot, spaces or tabs, then word lists, then the lexer's word end");
    let mut after_a_dot: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (index, list) in lists.split(")|(").enumerate() {
        let scope = dot_rule["captures"][(index + 2).to_string()]["name"]
            .as_str()
            .expect("a scope for each word list");
        after_a_dot
            .entry(scope.to_owned())
            .or_default()
            .extend(word_list(list));
    }
    assert_eq!(after_a_dot, alone);
}

#[test]
fn a_dot_on_an_earlier_line_gives_no_option_scope_so_a_built_in_option_keeps_its_own() {
    assert_eq!(
        scopes_of_word("let o = Hue.Some;", 0, "Some"),
        ["entity.name.type.option.pappaya"]
    );
    for source in ["let o = Hue.\n    Some;", "let o = Hue. \n\tSome;"] {
        assert_eq!(
            scopes_of_word(source, 1, "Some"),
            ["support.constant.option.pappaya"],
            "{source:?}"
        );
        assert_eq!(
            scopes_of_word(source, 1, "Some"),
            scopes_of_word("Some", 0, "Some"),
            "{source:?}"
        );
        let problems = mismatches(&grammar(STRICT_GRAMMAR), source, "option-on-the-next-line")
            .expect("the source lexes");
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}

const AFTER_THE_LEXERS_WORD: [char; 7] =
    ['\u{301}', '\u{345}', '\u{200c}', '\u{200d}', 'é', '١', 'Ω'];

fn lexer_error(source: &str) -> (&'static str, u32, u32) {
    let error = lex(source).expect_err("the lexer refuses the source");
    (error.code.id(), error.span.col, error.span.end_col)
}

#[test]
fn a_word_ends_where_the_lexers_word_ends_before_any_character_that_is_not_ascii() {
    assert!(!'\u{301}'.is_alphanumeric() && '\u{345}'.is_alphanumeric());
    for (source, wanted) in [
        ("once\u{301};", ("P0007", 1, 5)),
        ("once\u{345};", ("P0003", 1, 6)),
    ] {
        assert_eq!(lexer_error(source), wanted, "the lexer on {source:?}");
        assert_eq!(
            scopes_of_word(source, 0, "once"),
            ["invalid.illegal.reserved.pappaya"],
            "{source:?}"
        );
    }
    let mut words = keywords_and_reserved_words();
    words.insert("_".to_owned());
    for word in &words {
        let alone = scopes_of_word(word, 0, word);
        let reserved = RESERVED_FOR_EFFECTS.contains(&word.as_str());
        let width = u32::try_from(word.chars().count()).expect("a short word");
        for before in ["", "p.", "p. ", "return "] {
            let column = u32::try_from(before.chars().count()).expect("a short prefix") + 1;
            for after in AFTER_THE_LEXERS_WORD {
                let source = format!("{before}{word}{after};");
                assert_eq!(
                    scopes_of_word(&source, 0, word),
                    alone,
                    "{word:?} in {source:?}"
                );
                let wanted = if reserved && !after.is_alphanumeric() {
                    ("P0007", column, column + width)
                } else if after.is_alphanumeric() {
                    ("P0003", column, column + width + 1)
                } else {
                    ("P0003", column + width, column + width + 1)
                };
                assert_eq!(lexer_error(&source), wanted, "the lexer on {source:?}");
            }
            let source = format!("{before}{word}1;");
            let name = format!("{word}1");
            let wanted = if before.starts_with("p.") {
                "variable.other.member.pappaya"
            } else {
                "variable.other.pappaya"
            };
            assert_eq!(
                scopes_of_word(&source, 0, &name),
                [wanted],
                "{name:?} in {source:?}"
            );
            let problems = mismatches(&grammar(STRICT_GRAMMAR), &source, "touching-a-digit")
                .expect("a name with a digit lexes");
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        }
    }
}

#[test]
fn an_english_word_or_number_ends_before_any_character_that_is_not_an_ascii_name_character() {
    let form = "keyword.other.form.pappaya-english";
    let phrase = "keyword.operator.phrase.pappaya-english";
    let number = "constant.numeric.pappaya-english";
    for after in AFTER_THE_LEXERS_WORD {
        painted(ENGLISH_GRAMMAR, &format!("Say{after} the x."), "Say", form);
        painted(
            ENGLISH_GRAMMAR,
            &format!("Say the x using{after} the y."),
            "using",
            phrase,
        );
        painted(ENGLISH_GRAMMAR, &format!("Say 12{after}."), "12", number);
        painted(ENGLISH_GRAMMAR, &format!("Say {after}12."), "12", number);
    }
    for line in ["Say x12.", "Say 12x.", "Say _12.", "Say 12_."] {
        let scopes = scopes_at(ENGLISH_GRAMMAR, line, "12");
        assert!(
            !scopes.iter().any(|scope| scope == number),
            "12 in {line:?} got {scopes:?}"
        );
    }
    let scopes = scopes_at(ENGLISH_GRAMMAR, "Sayx the x.", "Say");
    assert!(
        !scopes.iter().any(|scope| scope == form),
        "Sayx got {scopes:?}"
    );
}

#[test]
fn the_docs_say_check_counts_columns_in_scalars_and_vs_code_in_utf_16() {
    let root = repo_root();
    for doc in [
        "editors/vscode/syntaxes/README.md",
        "docs/guide/13-building-and-running.md",
    ] {
        let text = fs::read_to_string(root.join(doc)).unwrap();
        for claim in [
            "`check` counts a column in Unicode scalar values and VS Code in UTF-16 code units",
            "In `function main() { let s = \"\u{1f980}a` and a line end, the line ends at column 30 for `check` and 31 for VS Code.",
            "P0002 at its opening quote (1:27)",
            "only ends the string scope at the line end",
        ] {
            assert!(text.contains(claim), "{doc} lacks {claim:?}");
        }
    }
}

#[test]
fn a_lone_carriage_return_ends_a_line_as_an_editor_reads_it() {
    assert_eq!(
        editor_lines("a\rb\r\nc\nd"),
        [(0, "a"), (2, "b"), (5, "c"), (7, "d")]
    );
    for source in ["a\rb\r\nc\nd", "\r\r\n\n", "x\r", "", "\n\r"] {
        assert_eq!(
            lines(source).collect::<Vec<_>>(),
            editor_lines(source),
            "{source:?}"
        );
    }
    let grammar = grammar(STRICT_GRAMMAR);
    let escaped = r#"function main() { let s = "a\nb\tc"; }"#;
    let problems = mismatches(&grammar, escaped, "escaped").expect("an escaped string lexes");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(scopes_by_line(&grammar, escaped).len(), 1);
    assert_eq!(
        scopes_of_word(escaped, 0, "c"),
        ["string.quoted.double.pappaya"],
        "{escaped:?}"
    );
    for line_end in ["\n", "\r\n", "\r"] {
        for (source, word, wanted) in [
            (
                format!("function{line_end}main() {{}}"),
                "main",
                "entity.name.function.call.pappaya",
            ),
            (
                format!("struct{line_end}Point {{}}"),
                "Point",
                "entity.name.type.pappaya",
            ),
            (
                format!("function main() {{ return p.{line_end}x; }}"),
                "x",
                "variable.other.pappaya",
            ),
        ] {
            assert_eq!(scopes_of_word(&source, 1, word), [wanted], "{source:?}");
            let problems = mismatches(&grammar, &source, "line-end")
                .unwrap_or_else(|| panic!("{source:?} lexes"));
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        }
        let crab = format!("function main() {{ let s = \"\u{1f980}a{line_end}b\"; }}");
        let error = lex(&crab).expect_err(&format!("{crab:?} must not lex"));
        assert_eq!(
            (error.code.id(), error.span.line, error.span.col),
            ("P0002", 1, 27),
            "{crab:?}"
        );
        let (_, first) = editor_lines(&crab)[0];
        assert_eq!(first.chars().count() + 1, 30, "{crab:?}");
        for word in ["\u{1f980}", "a"] {
            assert_eq!(
                scopes_of_word(&crab, 0, word),
                ["string.quoted.double.pappaya"],
                "{crab:?}"
            );
        }
        let unknown = "function main(){let s = \"\u{1f980}\"; @}";
        let error = lex(unknown).expect_err("an unknown character must not lex");
        assert_eq!(
            (error.code.id(), error.span.line, error.span.col),
            ("P0003", 1, 30),
            "{unknown:?}"
        );
        let split = format!("function main() {{ let s = \"a{line_end}b\"; }}");
        let error = lex(&split).expect_err(&format!("{split:?} must not lex"));
        assert_eq!(
            (error.code.id(), error.span.line, error.span.col),
            ("P0002", 1, 27),
            "{split:?}"
        );
        assert_eq!(
            scopes_of_word(&split, 0, "a"),
            ["string.quoted.double.pappaya"],
            "{split:?}"
        );
        assert_eq!(
            scopes_of_word(&split, 1, "b"),
            ["variable.other.pappaya"],
            "{split:?}"
        );
        assert_eq!(
            scopes_of_word(&split, 1, "\""),
            [
                "string.quoted.double.pappaya",
                "punctuation.definition.string.begin.pappaya"
            ],
            "{split:?}"
        );
        let reserved = format!("function{line_end}once() {{}}");
        let error = lex(&reserved).expect_err(&format!("{reserved:?} must not lex"));
        assert_eq!(
            (
                error.code.id(),
                error.span.line,
                error.span.col,
                error.span.end_line,
                error.span.end_col
            ),
            ("P0007", 2, 1, 2, 5),
            "{reserved:?}"
        );
        assert_eq!(
            scopes_of_word(&reserved, 1, "once"),
            ["invalid.illegal.reserved.pappaya"],
            "{reserved:?}"
        );
    }
}

#[test]
fn only_a_space_or_a_tab_separates_english_words_so_a_no_break_space_opens_no_form() {
    let form = "keyword.other.form.pappaya-english";
    let phrase = "keyword.operator.phrase.pappaya-english";
    let cases = |space: char| {
        [
            (format!("{space}Say the x."), "Say", form),
            (format!("Let the x be 1.{space}Say the x."), "Say", form),
            (format!("1.{space}Say 1."), "Say", form),
            (
                format!("Say the x followed{space}by the y."),
                "followed",
                phrase,
            ),
        ]
    };
    for space in [' ', '\t'] {
        for (line, word, scope) in cases(space) {
            painted(ENGLISH_GRAMMAR, &line, word, scope);
        }
    }
    for space in [
        '\u{a0}', '\u{2003}', '\u{3000}', '\u{85}', '\u{2028}', '\u{feff}',
    ] {
        for (line, word, scope) in cases(space) {
            let scopes = scopes_at(ENGLISH_GRAMMAR, &line, word);
            assert!(
                !scopes.iter().any(|given| given == scope),
                "{word:?} in {line:?} got {scopes:?}"
            );
        }
    }
}

#[test]
fn a_lone_underscore_after_function_stays_the_wildcard_while_a_longer_name_is_defined() {
    let grammar = grammar(STRICT_GRAMMAR);
    let wildcard = "variable.language.wildcard.pappaya";
    let defined = "entity.name.function.definition.pappaya";
    let called = "entity.name.function.call.pappaya";
    for (between, line, underscore, longer) in [
        (" ", 0, wildcard, defined),
        ("\t", 0, wildcard, defined),
        (" \t ", 0, wildcard, defined),
        ("\r", 1, wildcard, called),
        ("\r\n", 1, wildcard, called),
    ] {
        for (name, wanted) in [("_", underscore), ("_x", longer)] {
            let source = format!("function{between}{name}() {{}}");
            assert_eq!(scopes_of_word(&source, line, name), [wanted], "{source:?}");
            let problems = mismatches(&grammar, &source, "underscore")
                .unwrap_or_else(|| panic!("{source:?} lexes"));
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        }
    }
}

#[test]
fn the_lexer_check_reads_every_editor_line_a_token_covers() {
    let string = vec!["string.quoted.double.pappaya".to_owned()];
    let name = vec!["variable.other.pappaya".to_owned()];
    let expected = ["string.quoted"];
    let scopes = vec![
        vec![name.clone(), string.clone(), string.clone()],
        vec![string.clone(), string.clone()],
        vec![string.clone(), name.clone(), string.clone()],
    ];
    assert_eq!(first_unexpected(&scopes, (0, 1), (2, 1), &expected), None);
    assert_eq!(first_unexpected(&scopes, (0, 1), (1, 2), &expected), None);
    assert_eq!(
        first_unexpected(&scopes, (0, 1), (2, 2), &expected),
        Some((5, 2, &name))
    );
    assert_eq!(
        first_unexpected(&scopes, (0, 0), (0, 1), &expected),
        Some((0, 0, &name))
    );
}

fn snippet_program(body: &Value) -> String {
    let mut fields = BTreeMap::new();
    let field = Regex::new(r"\$\{([1-9]\d*):([^{}$]+)\}|\$([1-9]\d*)").unwrap();
    let mut program = String::new();
    for line in body.as_array().expect("snippet lines") {
        let line = line.as_str().expect("a snippet line");
        let expanded = field.replace_all(line, |parts: &regex::Captures<'_>| {
            if let Some(reference) = parts.get(3) {
                return String::clone(&fields[reference.as_str()]);
            }
            let value = parts[2].to_owned();
            assert!(fields.insert(parts[1].to_owned(), value.clone()).is_none());
            value
        });
        assert!(
            !expanded.contains('$'),
            "unsupported snippet field in {line}"
        );
        program.push_str(&expanded);
        program.push('\n');
    }
    program
}

#[test]
fn the_registered_snippets_run_with_their_default_fields() {
    let manifest = json("package.json");
    let snippets = manifest["contributes"]["snippets"]
        .as_array()
        .expect("snippets");
    assert_eq!(snippets.len(), REGISTRATIONS.len());
    let mut expected = BTreeMap::from(
        [
            ((".pap", "say"), "hello\n"),
            ((".pap", "let"), "hello\n"),
            ((".pap", "scores"), "fail\npass\npass\n"),
            ((".pap", "divide"), "3\n"),
            ((".papx", "main"), "hello\n"),
        ]
        .map(|((ext, prefix), text)| ((ext, prefix.to_owned()), text)),
    );
    for wanted in REGISTRATIONS {
        let entry = snippets
            .iter()
            .find(|item| item["language"] == wanted.id)
            .expect("language snippets");
        let source = json(entry["path"].as_str().expect("snippet path"));
        for snippet in source.as_object().expect("named snippets").values() {
            let prefix = snippet["prefix"].as_str().expect("prefix");
            let stdout = expected
                .remove(&(wanted.extension, prefix.to_owned()))
                .expect("known snippet");
            let work =
                pappaya_cli::conformance::Workspace::create_in(&std::env::temp_dir()).unwrap();
            let file = format!("example{}", wanted.extension);
            fs::write(work.folder().join(&file), snippet_program(&snippet["body"])).unwrap();
            let output = command::pappaya()
                .current_dir(work.folder())
                .args(["run", &file])
                .output()
                .expect("run snippet");
            assert!(output.status.success(), "{prefix}: {output:?}");
            assert_eq!(output.stdout, stdout.as_bytes(), "{prefix}");
            assert!(output.stderr.is_empty(), "{prefix}: {output:?}");
        }
    }
    assert!(expected.is_empty(), "missing snippets: {expected:?}");
}
