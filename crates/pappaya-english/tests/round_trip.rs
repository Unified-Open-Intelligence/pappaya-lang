mod refusal_rules;

use std::env;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use pappaya_english::{SourceFile, canonical, check, read, say_back};
use pappaya_syntax::ast::Program;
use pappaya_syntax::parse;
use refusal_rules::broken_refusal_rule;

const DEFAULT_CASES: usize = 2_000;
const SEED: u64 = 0x5eed_e791_15a7_0087;
const MAX_MUTATIONS: usize = 3;
const MAX_CUT_CHARS: usize = 5;
const FRAGMENTS: &[&str] = &[
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    ",",
    ";",
    "?",
    "=",
    "==",
    "!=",
    "-",
    "+",
    "*",
    "/",
    "%",
    "<",
    ">=",
    "not ",
    "and ",
    "or ",
    "inout ",
    "let ",
    "var ",
    "return ",
    "if ",
    "else ",
    "_",
    "0",
    "-1",
    "2",
    "0.5",
    "\"x\"",
    "\"\"",
    "x",
    "n",
    "it",
    "a",
    "the",
    "Some(",
    "Ok(",
    "Err(",
    "None",
    "true",
    "len(",
    "to_string(",
    "push(inout ",
    "[1]",
    "[]",
];

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn strict_lines(expect: &str) -> Option<String> {
    let lines: Vec<&str> = expect
        .lines()
        .filter_map(|line| line.strip_prefix("strict:"))
        .map(|line| line.strip_prefix(' ').unwrap_or(line))
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn programs_under(dir: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(dir).expect("folder") {
        let entry_path = entry.expect("entry").path();
        if entry_path.is_dir() {
            programs_under(&entry_path, found);
        } else if entry_path.extension().is_some_and(|ext| ext == "papx") {
            found.push(fs::read_to_string(&entry_path).expect("strict program"));
        } else if entry_path.extension().is_some_and(|ext| ext == "expect") {
            found.extend(strict_lines(
                &fs::read_to_string(&entry_path).expect("case"),
            ));
        }
    }
}

fn accepted(source: &str) -> Option<Program> {
    let program = parse(source).ok()?;
    pappaya_check::check(&program).ok()?;
    Some(program)
}

fn corpus() -> Vec<(String, Program)> {
    let mut found = Vec::new();
    for dir in ["conformance", "examples", "spec/english-conformance"] {
        programs_under(&repo().join(dir), &mut found);
    }
    found.sort();
    found.dedup();
    found
        .into_iter()
        .filter_map(|source| accepted(&source).map(|program| (source, program)))
        .collect()
}

fn round_trip_failure(source: &str, strict: &Program) -> Option<String> {
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let said = say_back(strict);
        let files = vec![SourceFile {
            name: "said.pap".to_string(),
            text: said.join("\n"),
        }];
        if let Err(refusal) = check(&files) {
            return Some(format!("its say-back is refused\n  {}", refusal.heading()));
        }
        let back = read(&files).expect("a checked program reads");
        (canonical(&back) != canonical(strict)).then(|| {
            format!(
                "its say-back maps to other strict code\n  said: {}",
                said.join("\n  said: ")
            )
        })
    }));
    match outcome {
        Ok(None) => None,
        Ok(Some(problem)) => Some(format!("{source}\n{problem}")),
        Err(_) => Some(format!("{source}\npanicked")),
    }
}

#[test]
fn every_accepted_strict_program_in_the_repo_reads_back_from_its_say_back() {
    let programs = corpus();
    assert!(
        programs.len() > 300,
        "only {} programs found",
        programs.len()
    );
    let failures: Vec<String> = programs
        .iter()
        .filter_map(|(source, program)| round_trip_failure(source, program))
        .collect();
    assert!(
        failures.is_empty(),
        "{}\n{} of {} programs round trip",
        failures.join("\n\n"),
        programs.len() - failures.len(),
        programs.len()
    );
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

fn mutate_once(text: &str, random: &mut Random) -> String {
    let bounds: Vec<usize> = text
        .char_indices()
        .map(|(at, _)| at)
        .chain([text.len()])
        .collect();
    let start = *random.pick(&bounds);
    let ends: Vec<usize> = bounds
        .into_iter()
        .filter(|&at| at >= start)
        .take(MAX_CUT_CHARS + 1)
        .collect();
    let end = *random.pick(&ends);
    let (head, middle, tail) = (&text[..start], &text[start..end], &text[end..]);
    match random.below(3) {
        0 => format!("{head}{tail}"),
        1 => format!("{head}{middle}{middle}{tail}"),
        _ => format!("{head}{}{middle}{tail}", random.pick(FRAGMENTS)),
    }
}

fn cases() -> usize {
    match env::var("PAPPAYA_FUZZ_CASES") {
        Ok(text) => text.parse().expect("PAPPAYA_FUZZ_CASES is a number"),
        Err(_) => DEFAULT_CASES,
    }
}

fn seed() -> u64 {
    match env::var("PAPPAYA_FUZZ_SEED") {
        Ok(text) => text
            .parse()
            .ok()
            .filter(|&seed| seed != 0)
            .expect("PAPPAYA_FUZZ_SEED is a non-zero number"),
        Err(_) => SEED,
    }
}

#[test]
fn accepted_mutants_read_back_from_their_say_back() {
    let seeds: Vec<String> = corpus().into_iter().map(|(source, _)| source).collect();
    let mut random = Random(seed());
    let mut tried = 0;
    let mut failures = Vec::new();
    for _ in 0..cases() {
        let mut text = random.pick(&seeds).clone();
        for _ in 0..=random.below(MAX_MUTATIONS) {
            text = mutate_once(&text, &mut random);
        }
        let Some(program) = accepted(&text) else {
            continue;
        };
        tried += 1;
        failures.extend(round_trip_failure(&text, &program));
    }
    assert!(
        tried * 20 > cases(),
        "only {tried} of {} mutants were accepted",
        cases()
    );
    assert!(
        failures.is_empty(),
        "{}\n{} of {tried} accepted mutants round trip",
        failures.join("\n\n"),
        tried - failures.len()
    );
}

const ENGLISH_FRAGMENTS: &[&str] = &[
    "the ",
    "a ",
    "and ",
    "or ",
    "not ",
    "is ",
    "are ",
    "more than ",
    "at least ",
    "(",
    ")",
    ", ",
    ". ",
    ": ",
    "; ",
    "\n",
    "\n1. ",
    "\n2. ",
    "\n1.1. ",
    "\n# Part\n",
    "1 ",
    "0 ",
    "-1 ",
    "2.5 ",
    "\"x\" ",
    "say ",
    "let ",
    "start ",
    "set ",
    "add ",
    "if ",
    "otherwise ",
    "while ",
    "for each ",
    "depending on ",
    "give back ",
    "stop",
    "with ",
    "of ",
    "in ",
    "to ",
    "using ",
    "followed by ",
    "plus ",
    "times ",
    "(1 is included)",
    "(1 is not included)",
    "whether ",
    "some ",
    "no value",
    "success with ",
    "failure with ",
    "the result of ",
    "the outcome of ",
    "a list of ",
    "an empty list of numbers",
    "'x'",
    "it ",
    "nothing",
    "true ",
    "false ",
];

fn english_seeds() -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(repo().join("spec/english-conformance"))
        .expect("cases")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "pap"))
        .map(|path| fs::read_to_string(path).expect("English case"))
        .collect();
    found.sort();
    found
}

fn english_mutant(text: &str, random: &mut Random) -> String {
    let bounds: Vec<usize> = text
        .char_indices()
        .map(|(at, _)| at)
        .chain([text.len()])
        .collect();
    let start = *random.pick(&bounds);
    let ends: Vec<usize> = bounds
        .into_iter()
        .filter(|&at| at >= start)
        .take(12)
        .collect();
    let end = *random.pick(&ends);
    let (head, middle, tail) = (&text[..start], &text[start..end], &text[end..]);
    match random.below(3) {
        0 => format!("{head}{tail}"),
        1 => format!("{head}{middle}{middle}{tail}"),
        _ => format!("{head}{}{middle}{tail}", random.pick(ENGLISH_FRAGMENTS)),
    }
}

fn strict_text_failure(program: &Program) -> Option<String> {
    let strict = pappaya_syntax::render(program);
    match pappaya_syntax::parse(&strict) {
        Err(error) => Some(format!(
            "its strict code does not parse back, so `run` would refuse what `check` accepts: {}\n{strict}",
            error.message
        )),
        Ok(parsed) if canonical(&parsed) != canonical(program) => Some(format!(
            "its strict code parses back to another program\n{strict}"
        )),
        Ok(parsed) => pappaya_check::check(&parsed).err().map(|errors| {
            format!(
                "its strict code is refused by the core when parsed back: {}\n{strict}",
                errors
                    .iter()
                    .map(|e| e.message.clone())
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        }),
    }
}

fn english_failure(text: &str, accepted: &mut usize) -> Option<String> {
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let files = vec![SourceFile {
            name: "mutant.pap".to_string(),
            text: text.to_string(),
        }];
        if let Err(refusal) = check(&files) {
            return broken_refusal_rule(&refusal);
        }
        *accepted += 1;
        let program = read(&files).expect("a checked program reads");
        if let Some(problem) = strict_text_failure(&program) {
            return Some(problem);
        }
        let said = say_back(&program);
        let again = vec![SourceFile {
            name: "said.pap".to_string(),
            text: said.join("\n"),
        }];
        match read(&again) {
            Err(refusal) => Some(format!(
                "its say-back is refused\n  said: {}\n  {}",
                said.join("\n  said: "),
                refusal.heading()
            )),
            Ok(back) => (canonical(&back) != canonical(&program)).then(|| {
                format!(
                    "its say-back maps to other strict code\n  said: {}",
                    said.join("\n  said: ")
                )
            }),
        }
    }));
    match outcome {
        Ok(None) => None,
        Ok(Some(problem)) => Some(format!("{text}\n{problem}")),
        Err(_) => Some(format!("{text}\npanicked")),
    }
}

#[test]
fn english_mutants_never_panic_and_accepted_ones_say_back_to_themselves() {
    let seeds = english_seeds();
    let mut random = Random(seed() ^ 0x0e11_0e11);
    let mut accepted = 0;
    let failures: Vec<String> = (0..cases())
        .filter_map(|_| {
            let mut text = random.pick(&seeds).clone();
            for _ in 0..=random.below(MAX_MUTATIONS) {
                text = english_mutant(&text, &mut random);
            }
            english_failure(&text, &mut accepted)
        })
        .collect();
    assert!(
        accepted * 50 > cases(),
        "only {accepted} of {} mutants were accepted",
        cases()
    );
    assert!(
        failures.is_empty(),
        "{}\n{} mutants fail ({accepted} accepted)",
        failures.join("\n\n"),
        failures.len()
    );
}

const PHRASES_IN_FORMS: [&[&str]; 4] = [
    &["program", "gives", "back"],
    &["no", "fields"],
    &["one", "of"],
    &["followed", "by"],
];

const WORDS_FROM_FORMER_FILE_PATHS: [&str; 7] =
    ["crates", "english", "match", "md", "rs", "spec", "tests"];

fn form_words() -> Vec<String> {
    let forms = fs::read_to_string(repo().join("spec/english-forms.md")).expect("the forms list");
    let mut words: Vec<String> = forms
        .split('`')
        .skip(1)
        .step_by(2)
        .flat_map(|snippet| {
            snippet
                .split(|c: char| !c.is_ascii_alphabetic())
                .filter(|w| w.len() > 1 && w.chars().all(|c| c.is_ascii_lowercase()))
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect();
    words.sort();
    words.dedup();
    words
}

fn upper_camel(words: &[&str]) -> String {
    words
        .iter()
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        })
        .collect()
}

fn named_programs(words: &[&str]) -> Vec<(&'static str, String)> {
    let lower = words.join("_");
    let upper = upper_camel(words);
    vec![
        (
            "local",
            format!(
                "function main(out: Stdout) {{\n    let {lower} = 1;\n    print(out, to_string({lower}));\n}}\n"
            ),
        ),
        (
            "parameter",
            format!(
                "function f({lower}: Int) -> Int {{\n    return {lower};\n}}\nfunction main(out: Stdout) {{\n    print(out, to_string(f(1)));\n}}\n"
            ),
        ),
        (
            "constant",
            format!(
                "let {upper} = 5;\nfunction main(out: Stdout) {{\n    print(out, to_string({upper}));\n}}\n"
            ),
        ),
        (
            "record",
            format!(
                "struct {upper} {{ x: Int }}\nfunction main(out: Stdout) {{\n    let w = {upper} {{ x: 1 }};\n    print(out, to_string(w.x));\n}}\n"
            ),
        ),
        (
            "empty record",
            format!(
                "struct {upper} {{}}\nfunction main(out: Stdout) {{\n    let w = {upper} {{}};\n    print(out, \"ok\");\n}}\n"
            ),
        ),
        (
            "choice",
            format!(
                "enum {upper} {{ Yes, Nope }}\nfunction main(out: Stdout) {{\n    let w = {upper}.Yes;\n    match w {{\n        {upper}.Yes => {{ print(out, \"y\"); }}\n        {upper}.Nope => {{ print(out, \"n\"); }}\n    }}\n}}\n"
            ),
        ),
        (
            "option",
            format!(
                "enum Answer {{ {upper}, Nope }}\nfunction main(out: Stdout) {{\n    let w = Answer.{upper};\n    match w {{\n        Answer.{upper} => {{ print(out, \"y\"); }}\n        Answer.Nope => {{ print(out, \"n\"); }}\n    }}\n}}\n"
            ),
        ),
        (
            "field",
            format!(
                "struct Shelf {{ {lower}: Int }}\nfunction main(out: Stdout) {{\n    let s = Shelf {{ {lower}: 1 }};\n    print(out, to_string(s.{lower}));\n}}\n"
            ),
        ),
        (
            "procedure",
            format!(
                "function {lower}(out: Stdout) {{\n    print(out, \"x\");\n}}\nfunction main(out: Stdout) {{\n    {lower}(out);\n}}\n"
            ),
        ),
        (
            "adjective",
            format!(
                "function is_{lower}(it: Int) -> Bool {{\n    return it > 5;\n}}\nfunction main(out: Stdout) {{\n    if is_{lower}(7) {{\n        print(out, \"y\");\n    }}\n}}\n"
            ),
        ),
    ]
}

#[test]
fn a_name_holding_any_word_of_exact_english_says_back_to_itself_in_every_role() {
    let mut words = form_words();
    assert_eq!(
        words.len(),
        173,
        "the lowercase words of two or more letters in the backticked text of the forms list"
    );
    words.extend(WORDS_FROM_FORMER_FILE_PATHS.map(str::to_string));
    words.sort();
    words.dedup();
    assert_eq!(
        words.len(),
        180,
        "all distinct name words, including earlier examples"
    );
    let mut tried = 0;
    let mut failures = Vec::new();
    let mut names: Vec<Vec<&str>> = words
        .iter()
        .flat_map(|word| {
            let word = word.as_str();
            [vec![word], vec![word, "day"], vec!["day", word]]
        })
        .collect();
    names.extend(PHRASES_IN_FORMS.iter().map(|phrase| phrase.to_vec()));
    for name in names {
        for (role, source) in named_programs(&name) {
            let Some(program) = accepted(&source) else {
                continue;
            };
            tried += 1;
            if let Some(problem) = round_trip_failure(&source, &program) {
                failures.push(format!("{role} named `{}`: {problem}", name.join(" ")));
            }
        }
    }
    assert_eq!(tried, 5382, "the named programs the core accepts");
    assert!(
        failures.is_empty(),
        "{}\n{} of {tried} named programs do not say back to themselves",
        failures.join("\n\n"),
        failures.len()
    );
}

#[test]
fn a_text_holding_any_character_the_core_keeps_says_back_and_reads_back() {
    let odd: Vec<char> = (0u32..0x20)
        .chain(0x7f..0xa1)
        .chain([0x2028, 0x2029, 0xfeff])
        .filter_map(char::from_u32)
        .filter(|c| !matches!(c, '\n' | '\r'))
        .collect();
    assert_eq!(odd.len(), 67, "the control and odd characters tried");
    let mut failures = Vec::new();
    for c in odd {
        let strict = format!("function main(out: Stdout) {{\n    print(out, \"a{c}b\");\n}}\n");
        let Some(program) = accepted(&strict) else {
            failures.push(format!("U+{:04X}: the core refuses it", c as u32));
            continue;
        };
        if let Some(problem) = round_trip_failure(&strict, &program) {
            failures.push(format!("U+{:04X}: {problem}", c as u32));
        }
        let files = vec![SourceFile {
            name: "main.pap".to_string(),
            text: format!("Say \"a{c}b\"."),
        }];
        match read(&files) {
            Ok(written) if canonical(&written) == canonical(&program) => {}
            Ok(_) => failures.push(format!(
                "U+{:04X}: the English maps to other strict code",
                c as u32
            )),
            Err(refusal) => failures.push(format!(
                "U+{:04X}: the English is refused: {}",
                c as u32,
                refusal.heading()
            )),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

const WRAP_LEAVES: [&str; 4] = ["()", "7", "\"e\"", "other()"];
const WRAP_DEPTH: usize = 4;
const WRAP_RESULTS: [&str; 4] = [
    "Result[Unit, String]",
    "Result[Int, String]",
    "Result[String, String]",
    "Result[Result[Int, String], String]",
];

fn wrapped_values(depth: usize) -> Vec<String> {
    let mut all: Vec<String> = WRAP_LEAVES.iter().map(|leaf| leaf.to_string()).collect();
    let mut last = all.clone();
    for _ in 0..depth {
        let next: Vec<String> = last
            .iter()
            .flat_map(|value| {
                [
                    format!("Ok({value})"),
                    format!("Err({value})"),
                    format!("{value}?"),
                ]
            })
            .filter(|value| {
                !value.starts_with("()?")
                    && !value.starts_with("7?")
                    && !value.starts_with("\"e\"?")
            })
            .collect();
        all.extend(next.iter().cloned());
        last = next;
    }
    all
}

fn wrapped_programs() -> Vec<String> {
    let values = wrapped_values(WRAP_DEPTH);
    let mut programs = Vec::new();
    for result in WRAP_RESULTS {
        for value in &values {
            programs.push(format!(
                "function other() -> Result[Int, String] {{\n    return Ok(1);\n}}\n\nfunction pick() -> {result} {{\n    return {value};\n}}\n\nfunction main(out: Stdout) -> Result[Unit, String] {{\n    print(out, \"a\");\n    let got = pick()?;\n    return Ok(());\n}}\n"
            ));
            programs.push(format!(
                "function other() -> Result[Int, String] {{\n    return Ok(1);\n}}\n\nfunction pick() -> {result} {{\n    let got = {value};\n    return got;\n}}\n\nfunction main(out: Stdout) -> Result[Unit, String] {{\n    print(out, \"a\");\n    let kept = pick()?;\n    return Ok(());\n}}\n"
            ));
            for body in [
                format!("if true {{\n        return {value};\n    }}\n    return {value};"),
                format!(
                    "if true {{\n        return {value};\n    }} else {{\n        return {value};\n    }}"
                ),
            ] {
                programs.push(format!(
                    "function other() -> Result[Int, String] {{\n    return Ok(1);\n}}\n\nfunction pick() -> {result} {{\n    {body}\n}}\n\nfunction main(out: Stdout) -> Result[Unit, String] {{\n    print(out, \"a\");\n    let kept = pick()?;\n    return Ok(());\n}}\n"
                ));
            }
        }
    }
    programs
}

#[test]
fn every_give_back_built_from_success_failure_and_passing_on_reads_back() {
    let mut tried = 0;
    let mut failures = Vec::new();
    for source in wrapped_programs() {
        let Some(program) = accepted(&source) else {
            continue;
        };
        tried += 1;
        if let Some(problem) = round_trip_failure(&source, &program) {
            failures.push(problem);
        }
    }
    assert_eq!(tried, 265, "the programs the core accepts");
    assert!(
        failures.is_empty(),
        "{}\n{} of {tried} programs do not read back from their say-back",
        failures.join("\n\n"),
        failures.len()
    );
}

#[test]
fn a_division_whose_kind_only_the_core_knows_is_said_with_the_note_its_kind_needs() {
    let cases = [
        ("let d: Int = [][0] / [][0];", true),
        ("let d: Float = [][0] / [][0];", false),
        ("let d: Int = -([][0] / [][0]);", true),
        ("let d: Int = [[][0] / [][0]][0];", true),
        ("let s: String = to_string([][0] / [][0]);", true),
        ("let d: Float = -([][0] / [][0]);", false),
    ];
    for (statement, holds_the_note) in cases {
        let strict = format!("function main() {{\n    {statement}\n}}\n");
        let program = parse(&strict).expect("the strict program parses");
        assert!(
            pappaya_check::check(&program).is_ok(),
            "{statement}: the core accepts it"
        );
        let said = say_back(&program);
        assert_eq!(
            said.join("\n").contains("(the remainder is dropped)"),
            holds_the_note,
            "{statement}: {said:?}"
        );
        let files = [SourceFile {
            name: "main.pap".to_string(),
            text: said.join("\n") + "\n",
        }];
        let read_back = read(&files).unwrap_or_else(|r| panic!("{statement}: {r}"));
        assert_eq!(canonical(&read_back), canonical(&program), "{statement}");
        assert!(check(&files).is_ok(), "{statement}: the say-back checks");
    }
}
