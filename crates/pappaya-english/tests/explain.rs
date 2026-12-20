mod rewrites;

use std::fs;
use std::path::{Path, PathBuf};

use pappaya_diag::{Code, Diagnostic};
use pappaya_english::{core_message_patterns, explained_by};

fn crate_sources(name: &str) -> Vec<PathBuf> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(name)
        .join("src");
    let mut files = Vec::new();
    let mut folders = vec![src];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).expect("readable source folder") {
            let entry_path = entry.expect("readable entry").path();
            if entry_path.is_dir() {
                folders.push(entry_path);
            } else if entry_path.extension().is_some_and(|e| e == "rs") {
                files.push(entry_path);
            }
        }
    }
    files
}

fn string_literals(source: &str) -> Vec<String> {
    let chars: Vec<char> = source.chars().collect();
    let mut literals = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        match chars[at] {
            '\'' => at += char_literal_length(&chars[at..]),
            '"' => {
                let mut literal = String::new();
                at += 1;
                while at < chars.len() && chars[at] != '"' {
                    if chars[at] == '\\' && at + 1 < chars.len() {
                        literal.push(chars[at]);
                        at += 1;
                    }
                    literal.push(chars[at]);
                    at += 1;
                }
                literals.push(literal);
                at += 1;
            }
            _ => at += 1,
        }
    }
    literals
}

fn char_literal_length(from_quote: &[char]) -> usize {
    match from_quote {
        ['\'', '\\', _, '\'', ..] => 4,
        ['\'', _, '\'', ..] => 3,
        _ => 1,
    }
}

fn with_open_holes(literal: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in literal.chars() {
        match (c, inside) {
            ('{', false) => {
                inside = true;
                out.push_str("{}");
            }
            ('}', true) => inside = false,
            (_, true) => {}
            _ => out.push(c),
        }
    }
    out
}

fn checker_messages() -> Vec<String> {
    ["pappaya-check", "pappaya-syntax"]
        .iter()
        .flat_map(|name| crate_sources(name))
        .flat_map(|file| string_literals(&fs::read_to_string(file).expect("readable source")))
        .map(|literal| with_open_holes(&literal))
        .collect()
}

#[test]
fn every_core_message_explained_is_one_the_checker_sends() {
    let messages = checker_messages();
    let missing: Vec<String> = core_message_patterns()
        .filter(|(_, pattern)| !messages.iter().any(|m| m == pattern))
        .map(|(code, pattern)| format!("{code}: {pattern}"))
        .collect();
    assert!(
        missing.is_empty(),
        "the checker no longer sends these messages, so their English is never used:\n{}",
        missing.join("\n")
    );
}

const PROBES: &[&str] = &[
    "function main() { let x = -\"a\"; }",
    "function main() { var x = 1; push(inout x, 1); }",
    "function main() { let n = len(1); }",
    "struct P { a: Int } function main() { let p = P { a: 1, a: 2 }; }",
    "struct P { a: Int } function main() { let p = P { a: 1, b: 2 }; }",
    "struct S { x: List } function main() { }",
    "struct S { x: Result[Int] } function main() { }",
    "struct S { x: Int[Int] } function main() { }",
    "function main() { let xs = [1]; let y = xs[\"a\"]; }",
    "enum C { A(Int) } function main() { match C.A(1) { C.A(n) => { n = 2; } } }",
    "function main() { let c = Nope.A; }",
    "function main() { let r = Nope { a: 1 }; }",
    "function main() { match 1 { None => { } _ => { } } }",
    "function main() { match 1 { \"a\" => { } _ => { } } }",
    "enum C { A } function main() { match 1 { C.A => { } _ => { } } }",
    "enum C { A(Int) } function main() { let c = C.A(1, 2); }",
    "function main() { let x = 1; let y = x.a; }",
];

const SENT_ONLY_WITH_NOTHING_ELSE_REFUSED: &[&str] = &["cannot infer the type of {}; {}"];

fn diagnostics_of(strict: &str) -> Vec<Diagnostic> {
    match pappaya_syntax::parse(strict) {
        Err(diagnostic) => vec![diagnostic],
        Ok(program) => pappaya_check::check(&program).err().unwrap_or_default(),
    }
}

fn strict_programs() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    let mut programs: Vec<String> = fs::read_dir(&root)
        .expect("readable conformance folder")
        .map(|entry| entry.expect("readable entry").path())
        .filter(|path| path.is_dir())
        .flat_map(|folder| fs::read_dir(folder).expect("readable rule folder"))
        .map(|entry| entry.expect("readable entry").path())
        .filter(|path| path.extension().is_some_and(|e| e == "papx"))
        .map(|path| fs::read_to_string(path).expect("readable program"))
        .collect();
    programs.extend(PROBES.iter().map(|probe| probe.to_string()));
    programs
}

fn reachable_from_english(diagnostic: &Diagnostic) -> bool {
    !diagnostic.code.id().starts_with('P') || diagnostic.code == Code::NestedTooDeeply
}

fn sent_by_the_core() -> Vec<Diagnostic> {
    strict_programs()
        .iter()
        .flat_map(|program| diagnostics_of(program))
        .filter(reachable_from_english)
        .collect()
}

#[test]
fn every_message_the_core_sends_has_english() {
    let unexplained: Vec<String> = sent_by_the_core()
        .iter()
        .filter(|d| explained_by(d.code.id(), &d.message).is_none())
        .map(|d| format!("{}: {}", d.code.id(), d.message))
        .collect();
    assert!(
        unexplained.is_empty(),
        "the core sends these messages, which have no English:\n{}",
        unexplained.join("\n")
    );
}

#[test]
fn every_template_matches_a_message_sent_under_its_own_code() {
    let sent = sent_by_the_core();
    let untriggered: Vec<String> = core_message_patterns()
        .filter(|(_, pattern)| !SENT_ONLY_WITH_NOTHING_ELSE_REFUSED.contains(pattern))
        .filter(|(code, pattern)| {
            !sent
                .iter()
                .any(|d| d.code.id() == *code && explained_by(code, &d.message) == Some(*pattern))
        })
        .map(|(code, pattern)| format!("{code}: {pattern}"))
        .collect();
    assert!(
        untriggered.is_empty(),
        "no strict program in conformance/ or the probes makes the core send these, under their code:\n{}",
        untriggered.join("\n")
    );
}

#[test]
fn every_code_the_checker_sends_has_english() {
    let explained: Vec<&str> = core_message_patterns().map(|(code, _)| code).collect();
    let sent: Vec<String> = crate_sources("pappaya-check")
        .into_iter()
        .chain(
            crate_sources("pappaya-syntax")
                .into_iter()
                .filter(|f| f.ends_with("nesting.rs")),
        )
        .flat_map(|file| codes_named(&fs::read_to_string(file).expect("readable source")))
        .collect();
    let codes = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../pappaya-diag/src/lib.rs"),
    )
    .expect("readable code list");
    let missing: Vec<String> = sent
        .iter()
        .filter_map(|variant| code_id(&codes, variant))
        .filter(|id| !explained.contains(&id.as_str()))
        .collect();
    assert!(missing.is_empty(), "no English for the core's {missing:?}");
}

fn codes_named(source: &str) -> Vec<String> {
    source
        .split("Code::")
        .skip(1)
        .map(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect()
        })
        .collect()
}

fn code_id(codes: &str, variant: &str) -> Option<String> {
    let line = codes
        .lines()
        .find(|line| line.trim_start().starts_with(&format!("{variant} =")))?;
    line.split('"').nth(1).map(str::to_string)
}

#[test]
fn each_core_message_finds_its_own_template() {
    let cases = [
        (
            "E0100",
            "expected List[Int], found String",
            "expected {}, found {}",
        ),
        (
            "E0100",
            "expected a List, found Int",
            "expected a List, found {}",
        ),
        (
            "E0100",
            "`+` needs two Ints, two Floats or two Strings, found Int and String",
            "`{}` needs {}, found {}",
        ),
        (
            "E0110",
            "field `age` is given twice",
            "field `{}` is given twice",
        ),
        (
            "E0110",
            "record `Patient` has no field `age`",
            "record `{}` has no field `{}`",
        ),
        (
            "E0113",
            "`x` is already defined in this function",
            "`{}` is already defined in this function",
        ),
        ("E0113", "`x` is already defined", "`{}` is already defined"),
        (
            "E0200",
            "loop item `n` cannot change; copy it into a `var`",
            "loop item `{}` cannot change; copy it into a `var`",
        ),
    ];
    for (code, message, pattern) in cases {
        assert_eq!(explained_by(code, message), Some(pattern), "{message}");
    }
    assert_eq!(explained_by("E0100", "something new"), None);
    assert_eq!(
        explained_by("E0105", "expected List[Int], found String"),
        None
    );
}

#[test]
fn the_literal_scanner_reads_escapes_and_holes() {
    assert_eq!(
        string_literals(r#"format!("a \"{x}\" b", y) + "c""#),
        [r#"a \"{x}\" b"#, "c"]
    );
    assert_eq!(
        string_literals(r#"if c == '"' && d == '\'' { "e" } else { 'a: "f" }"#),
        ["e", "f"]
    );
    assert_eq!(with_open_holes("`{name}` is {what}"), "`{}` is {}");
}

fn rewrite_in(literal: &str) -> bool {
    let quotes_a_sentence = literal.split('`').skip(1).step_by(2).any(|fragment| {
        fragment.starts_with(|c: char| c.is_ascii_uppercase())
            && (fragment.ends_with('.') || fragment.ends_with(':'))
    });
    quotes_a_sentence || !rewrites::rewrite_words_in(literal).is_empty()
}

#[test]
fn no_message_the_reader_writes_proposes_a_rewrite() {
    let core_patterns: Vec<&str> = core_message_patterns()
        .map(|(_, pattern)| pattern)
        .collect();
    let mut literals_read = 0;
    let rewrites: Vec<String> = crate_sources("pappaya-english")
        .into_iter()
        .flat_map(|file| string_literals(&fs::read_to_string(file).expect("readable source")))
        .inspect(|_| literals_read += 1)
        .filter(|literal| !core_patterns.contains(&with_open_holes(literal).as_str()))
        .filter(|literal| rewrite_in(literal))
        .collect();
    assert!(rewrites.is_empty(), "{}", rewrites.join("\n"));
    assert!(
        literals_read >= FEWEST_LITERALS,
        "only {literals_read} literals read"
    );
}

const FEWEST_LITERALS: usize = 500;
