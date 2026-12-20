mod common;
mod guide_examples;
mod root;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{Scratch, text};
use guide_examples::{Language, all_examples};
use pappaya_check::resolved::{
    self, Arg, Arith, Expr, ExprKind, FloatArith, Operation, Place, Step, Stmt,
};
use pappaya_cli::conformance::{Expectation, parse_expectation};
use pappaya_english::{SourceFile, english_files_in, say_back};
use pappaya_syntax::parse;
use root::repo_root;

const CONFORMANCE: &str = "conformance";
const ENGLISH_CASES: &str = "spec/english-conformance";
const EXAMPLES: &str = "examples";
const BENCH_FOLDERS: [&str; 2] = ["bench/programs", "bench/probes"];
const BENCH_CHECK_ROWS: &str = "bench/rows/check";
const REFUSED_GUIDE_STATUS: i32 = 3;
const STOPPING_NOTE: [&str; 5] = ["(", "stopping", "on", "failure", ")"];
const REMAINDER_NOTE: [&str; 6] = ["(", "the", "remainder", "is", "dropped", ")"];
const BRACKETED_FAILURE: [&str; 5] = ["give", "back", "(", "failure", "with"];
const RESULT_OF: [&str; 3] = ["the", "result", "of"];
const OUTCOME_OF: [&str; 3] = ["the", "outcome", "of"];
const REMAINDER_OF: [&str; 3] = ["the", "remainder", "of"];
const DIVIDED_BY: [&str; 2] = ["divided", "by"];

const OLD_FORM_REFUSALS: [(&str, &str); 8] = [
    ("e14-result-without-its-note-in-a-procedure", "G0009"),
    ("e14-result-without-its-note-in-the-program", "G0009"),
    (
        "e14-result-without-its-note-of-another-failure-kind",
        "G0009",
    ),
    ("e8-give-back-failure-in-brackets", "G0003"),
    ("e7-division-without-its-note", "G0009"),
    ("e7-remainder-note-on-decimals", "G0003"),
    ("e7-division-of-unknown-items-without-its-note", "G0009"),
    ("e7-remainder-note-on-unknown-decimal-items", "G0003"),
];

const CHECK: &str = "To check using n (number), giving number or failure of text:\n1. If the n is 12, give back failure with \"twelve\".\n2. Give back the n.\n";
const RUN_HEAD: &str = "To run, giving nothing or failure of text:\n";
const RUN_TAIL: &str =
    "2. Say \"carried on\".\nThe program gives back nothing or failure of text.\nRun.\n";
const NESTED: &str = "To check, giving (number or failure of text) or failure of text:\n";
const NESTED_TAIL: &str = "Depending on the outcome of check:\n1. If it is success with inner, say \"success\".\n2. If it is failure with why, say why.\n";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Behaviour {
    Refused(String),
    Ran {
        status: Option<i32>,
        stdout: String,
        stderr: String,
    },
}

struct Flip {
    before: String,
    after: String,
    behaviours: [Behaviour; 2],
    shows: [&'static str; 2],
}

struct Case {
    name: String,
    lines: Vec<String>,
}

impl Case {
    fn tagged(&self, tag: &str) -> Vec<String> {
        self.lines
            .iter()
            .filter_map(|line| line.strip_prefix(tag))
            .map(|rest| rest.strip_prefix(' ').unwrap_or(rest).to_string())
            .collect()
    }

    fn accepted(&self) -> bool {
        self.tagged("expect:") == ["accept"]
    }
}

struct Positive {
    name: String,
    files: Vec<SourceFile>,
}

#[derive(Default)]
struct Sentence {
    shown: String,
    words: Vec<String>,
    whole_divisions: usize,
    decimal_divisions: usize,
}

#[derive(Default)]
struct Level {
    result: Option<bool>,
    division: bool,
    remainder: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Scan {
    bracketed_failures: usize,
    unnoted_results: usize,
    unnoted_divisions: usize,
}

impl Scan {
    fn close(&mut self, level: Level) {
        self.end_result(level.result);
        self.unnoted_divisions += usize::from(level.division);
    }

    fn end_result(&mut self, result: Option<bool>) {
        self.unnoted_results += usize::from(result == Some(true));
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn shown(path: &Path) -> String {
    path.strip_prefix(repo_root())
        .unwrap_or(path)
        .display()
        .to_string()
}

fn one_file(name: &str, english: String) -> Vec<SourceFile> {
    vec![SourceFile {
        name: name.to_string(),
        text: english,
    }]
}

fn said_back(strict: &str) -> String {
    let program = parse(strict).expect("an accepted strict program parses");
    say_back(&program).join("\n") + "\n"
}

fn says_files(case: &Case) -> Vec<SourceFile> {
    let mut files: Vec<SourceFile> = Vec::new();
    for line in &case.lines {
        if let Some(name) = line.strip_prefix("says-file: ") {
            files.push(SourceFile {
                name: name.to_string(),
                text: String::new(),
            });
        } else if let Some(said) = line.strip_prefix("says: ") {
            if files.is_empty() {
                files.push(SourceFile {
                    name: format!("{}.pap", case.name),
                    text: String::new(),
                });
            }
            let file = files.last_mut().expect("a file to say into");
            file.text.push_str(said);
            file.text.push('\n');
        }
    }
    files
}

fn cases_dir() -> PathBuf {
    repo_root().join(ENGLISH_CASES)
}

fn cases() -> Vec<Case> {
    let mut paths: Vec<PathBuf> = fs::read_dir(cases_dir())
        .expect("the English cases")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "expect"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| Case {
            name: path
                .file_stem()
                .expect("a case name")
                .to_string_lossy()
                .into_owned(),
            lines: read(path).lines().map(str::to_string).collect(),
        })
        .collect()
}

fn english_source(case: &Case) -> Option<Vec<SourceFile>> {
    let dir = cases_dir();
    let name = format!("{}.pap", case.name);
    let folder = dir.join(&case.name);
    if dir.join(&name).exists() {
        return Some(one_file(&name, read(&dir.join(&name))));
    }
    let names = english_files_in(&folder).ok()?;
    Some(
        names
            .into_iter()
            .map(|name| SourceFile {
                text: read(&folder.join(&name)),
                name,
            })
            .collect(),
    )
}

fn english_case_programs() -> Vec<Positive> {
    let mut out = Vec::new();
    for case in cases().iter().filter(|case| case.accepted()) {
        if let Some(files) = english_source(case) {
            out.push(Positive {
                name: case.name.clone(),
                files,
            });
        }
        out.push(Positive {
            name: format!("{} says", case.name),
            files: says_files(case),
        });
    }
    out
}

fn strict_cases_in(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .expect("a conformance folder")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            strict_cases_in(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "papx") {
            out.push(path);
        }
    }
}

fn refused_by_the_checker(expect: &Expectation) -> bool {
    matches!(expect, Expectation::Error(_) | Expectation::Fix(_))
}

fn strict_case_programs() -> Vec<Positive> {
    let mut paths = Vec::new();
    strict_cases_in(&repo_root().join(CONFORMANCE), &mut paths);
    paths
        .into_iter()
        .filter(|path| {
            let header = parse_expectation(&read(&path.with_extension("expect")))
                .unwrap_or_else(|problem| panic!("{}: {problem}", path.display()));
            !refused_by_the_checker(&header.expect)
        })
        .map(|path| Positive {
            name: shown(&path),
            files: one_file("main.pap", said_back(&read(&path))),
        })
        .collect()
}

fn example_programs() -> Vec<Positive> {
    let mut paths: Vec<PathBuf> = fs::read_dir(repo_root().join(EXAMPLES))
        .expect("the examples")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    paths.sort();
    paths
        .into_iter()
        .filter_map(|path| program_file(&path))
        .collect()
}

fn program_file(path: &Path) -> Option<Positive> {
    let english = match path.extension().and_then(|ext| ext.to_str()) {
        Some("pap") => read(path),
        Some("papx") => said_back(&read(path)),
        _ => return None,
    };
    Some(Positive {
        name: shown(path),
        files: one_file("main.pap", english),
    })
}

fn refused_by_a_check_row() -> Vec<String> {
    fs::read_dir(repo_root().join(BENCH_CHECK_ROWS))
        .expect("the check rows")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "row"))
        .filter_map(|path| {
            let row = read(&path);
            let field = |key: &str| {
                row.lines()
                    .find_map(|line| line.strip_prefix(key))
                    .map(str::to_string)
            };
            let refused = field("status: ").is_some_and(|status| status != "0");
            field("program: ").filter(|_| refused)
        })
        .collect()
}

fn bench_programs() -> Vec<Positive> {
    let refused = refused_by_a_check_row();
    let mut paths: Vec<PathBuf> = BENCH_FOLDERS
        .iter()
        .flat_map(|folder| fs::read_dir(repo_root().join(folder)).expect("a bench folder"))
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| !refused.contains(&shown(path)))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .filter_map(|path| program_file(&path))
        .collect()
}

fn guide_programs() -> Vec<Positive> {
    let mut out = Vec::new();
    for example in all_examples() {
        if example.status != Some(REFUSED_GUIDE_STATUS) {
            let english = match example.language {
                Language::Strict => said_back(&example.program),
                Language::English => example.program.clone(),
            };
            out.push(Positive {
                name: example.location.clone(),
                files: one_file("example.pap", english),
            });
        }
        for (case, draft) in &example.english {
            out.push(Positive {
                name: format!("{} draft {case}", example.location),
                files: one_file(&format!("{case}.pap"), draft.clone()),
            });
        }
    }
    out
}

fn positive_programs() -> Vec<Positive> {
    let mut out = english_case_programs();
    out.extend(strict_case_programs());
    out.extend(example_programs());
    out.extend(bench_programs());
    out.extend(guide_programs());
    out
}

fn count_in_expr(
    expr: &Expr,
    sentences: &mut BTreeMap<usize, Sentence>,
    at: &dyn Fn(&Expr) -> Option<usize>,
) {
    if let ExprKind::Binary { operation, .. } = &expr.kind
        && let Some(index) = at(expr)
    {
        let sentence = sentences.entry(index).or_default();
        match operation {
            Operation::IntArith(Arith::Div) => sentence.whole_divisions += 1,
            Operation::FloatArith(FloatArith::Div) => sentence.decimal_divisions += 1,
            _ => {}
        }
    }
    let mut inner: Vec<&Expr> = Vec::new();
    match &expr.kind {
        ExprKind::Literal(_) | ExprKind::Local(_) | ExprKind::None => {}
        ExprKind::Negate(_, value)
        | ExprKind::Not(value)
        | ExprKind::Try(value)
        | ExprKind::Field { record: value, .. }
        | ExprKind::Wrapped { value, .. } => inner.push(value),
        ExprKind::Binary { left, right, .. } => inner.extend([left.as_ref(), right.as_ref()]),
        ExprKind::Index { list, index } => inner.extend([list.as_ref(), index.as_ref()]),
        ExprKind::Call { args, .. } => {
            for arg in args {
                match arg {
                    Arg::Value(value) => inner.push(value),
                    Arg::Inout(place) => inner.extend(place_exprs(place)),
                }
            }
        }
        ExprKind::Record { fields, .. } => inner.extend(fields.iter().map(|(_, value)| value)),
        ExprKind::Variant { values, .. } | ExprKind::List(values) => inner.extend(values.iter()),
    }
    for value in inner {
        count_in_expr(value, sentences, at);
    }
}

fn place_exprs(place: &Place) -> Vec<&Expr> {
    place
        .steps
        .iter()
        .filter_map(|step| match step {
            Step::Index(index) => Some(index),
            Step::Field(..) => None,
        })
        .collect()
}

fn count_in_block(
    stmts: &[Stmt],
    sentences: &mut BTreeMap<usize, Sentence>,
    at: &dyn Fn(&Expr) -> Option<usize>,
) {
    for stmt in stmts {
        let mut exprs: Vec<&Expr> = Vec::new();
        let mut blocks: Vec<&[Stmt]> = Vec::new();
        match stmt {
            Stmt::Let { value, .. } | Stmt::Expr(value) => exprs.push(value),
            Stmt::Assign { target, value } => {
                exprs.extend(place_exprs(target));
                exprs.push(value);
            }
            Stmt::Return { value, .. } => exprs.extend(value.iter()),
            Stmt::If {
                arms, otherwise, ..
            } => {
                for (cond, body) in arms {
                    exprs.push(cond);
                    blocks.push(body);
                }
                blocks.push(otherwise);
            }
            Stmt::While { condition, body } => {
                exprs.push(condition);
                blocks.push(body);
            }
            Stmt::For { list, body, .. } => {
                exprs.push(list);
                blocks.push(body);
            }
            Stmt::Match { scrutinee, cases } => {
                exprs.push(scrutinee);
                blocks.extend(cases.iter().map(|case| &case.body.statements[..]));
            }
        }
        for expr in exprs {
            count_in_expr(expr, sentences, at);
        }
        for block in blocks {
            count_in_block(block, sentences, at);
        }
    }
}

fn procedure_name(head: &[String]) -> Option<Vec<String>> {
    let (to, rest) = head.split_first()?;
    let name: Vec<String> = rest
        .iter()
        .take_while(|word| !matches!(word.as_str(), "using" | "," | ":"))
        .cloned()
        .collect();
    (to == "to" && !name.is_empty()).then_some(name)
}

fn starts(words: &[String], at: usize, phrase: &[&str]) -> bool {
    words.len() >= at + phrase.len() && phrase.iter().zip(&words[at..]).all(|(w, word)| word == w)
}

fn fails(words: &[String], at: usize, procedures: &[(Vec<String>, bool)]) -> bool {
    procedures
        .iter()
        .filter(|(name, _)| {
            words.len() >= at + name.len() && words[at..at + name.len()] == name[..]
        })
        .max_by_key(|(name, _)| name.len())
        .is_some_and(|(_, fails)| *fails)
}

fn boundary_note_end(words: &[String], open: usize) -> Option<usize> {
    let mut depth = 0;
    let close = (open..words.len()).find(|&at| {
        match words[at].as_str() {
            "(" => depth += 1,
            ")" => depth -= 1,
            _ => {}
        }
        depth == 0
    })?;
    let inside = &words[open + 1..close];
    let boundary = inside.ends_with(&["is".to_string(), "included".to_string()])
        || inside.ends_with(&["is".to_string(), "not".to_string(), "included".to_string()]);
    boundary.then_some(close + 1)
}

fn scan(words: &[String], procedures: &[(Vec<String>, bool)]) -> Scan {
    let mut found = Scan::default();
    let mut levels = vec![Level::default()];
    let mut at = 0;
    while at < words.len() {
        let level = levels.last_mut().expect("a level");
        found.bracketed_failures += usize::from(starts(words, at, &BRACKETED_FAILURE));
        if starts(words, at, &STOPPING_NOTE) {
            level.result = None;
            at += STOPPING_NOTE.len();
            continue;
        }
        if starts(words, at, &REMAINDER_NOTE) {
            level.division = false;
            at += REMAINDER_NOTE.len();
            continue;
        }
        if words[at] == "("
            && let Some(end) = boundary_note_end(words, at)
        {
            at = end;
            continue;
        }
        if starts(words, at, &REMAINDER_OF) {
            level.remainder = true;
        } else if starts(words, at, &DIVIDED_BY) && level.remainder {
            level.remainder = false;
        } else if starts(words, at, &DIVIDED_BY) {
            found.unnoted_divisions += usize::from(level.division);
            level.division = true;
        } else if starts(words, at, &RESULT_OF) {
            found.end_result(level.result);
            level.result = Some(fails(words, at + RESULT_OF.len(), procedures));
        } else if starts(words, at, &OUTCOME_OF) {
            found.end_result(level.result);
            level.result = Some(false);
        } else if words[at] == "(" {
            levels.push(Level::default());
        } else if words[at] == ")" && levels.len() > 1 {
            let closed = levels.pop().expect("an open level");
            found.close(closed);
        }
        at += 1;
    }
    for level in levels {
        found.close(level);
    }
    found
}

fn old_forms_in(files: &[SourceFile]) -> Result<Vec<String>, String> {
    let checked = pappaya_english::check(files).map_err(|refusal| refusal.to_string())?;
    let strict = checked.in_strict_code();
    let said = strict.origins.said();
    let index_of = |span| {
        strict
            .origins
            .of(span)
            .and_then(|found| said.iter().position(|s| std::ptr::eq(s, found)))
    };
    let mut sentences: BTreeMap<usize, Sentence> = said
        .iter()
        .enumerate()
        .map(|(index, s)| {
            let sentence = Sentence {
                shown: s.sentence.clone(),
                words: words(&s.sentence),
                ..Sentence::default()
            };
            (index, sentence)
        })
        .collect();
    let at = |expr: &Expr| index_of(expr.span);
    let mut procedures = Vec::new();
    for function in strict.program.functions() {
        count_in_block(&function.body.statements, &mut sentences, &at);
        let head =
            index_of(function.span).and_then(|index| procedure_name(&sentences[&index].words));
        if let Some(name) = head {
            procedures.push((name, matches!(function.ret, resolved::Ty::Result(..))));
        }
    }
    let mut found = Vec::new();
    for sentence in sentences.values() {
        let scanned = scan(&sentence.words, &procedures);
        let shown = &sentence.shown;
        if scanned.bracketed_failures > 0 {
            found.push(format!("a failure in brackets after Give back: {shown}"));
        }
        if scanned.unnoted_divisions > sentence.decimal_divisions {
            found.push(format!("whole numbers divided with no note: {shown}"));
        }
        if scanned.unnoted_results > 0 {
            found.push(format!(
                "the result of a procedure that can fail, with no note: {shown}"
            ));
        }
    }
    Ok(found)
}

#[test]
fn no_positive_program_keeps_an_old_form() {
    let programs = positive_programs();
    let mut problems = Vec::new();
    for program in &programs {
        match old_forms_in(&program.files) {
            Ok(found) => {
                problems.extend(found.into_iter().map(|f| format!("{}: {f}", program.name)))
            }
            Err(refusal) => problems.push(format!("{}: refused: {refusal}", program.name)),
        }
    }
    assert!(
        problems.is_empty(),
        "{} of {} positive programs:\n{}",
        problems.len(),
        programs.len(),
        problems.join("\n")
    );
}

#[test]
fn the_sweep_reads_every_kind_of_positive_program() {
    let programs = positive_programs();
    let from = |prefix: &str| {
        programs
            .iter()
            .filter(|p| p.name.starts_with(prefix))
            .count()
    };
    assert!(from(CONFORMANCE) > 0, "strict cases are swept");
    assert!(from(EXAMPLES) > 0, "examples are swept");
    assert!(from("bench/") > 0, "bench programs are swept");
    assert!(
        programs
            .iter()
            .all(|p| !p.name.ends_with("balanced-joins-800.pap")),
        "a program its check row expects refused is not swept"
    );
    assert!(from("docs/guide") > 0, "guide programs are swept");
    assert!(
        programs.iter().any(|p| p.name.ends_with(" says")),
        "English cases are swept"
    );
}

#[test]
fn an_edit_is_one_word_or_one_pair_of_brackets() {
    let said = |english: &str| words(english);
    assert_eq!(said("Say 7.5 (x)."), ["say", "7.5", "(", "x", ")", "."]);
    assert_eq!(
        edited_words(&said("Give back the x."), &said("Give back the y.")),
        Some(vec!["x".to_string(), "y".to_string()])
    );
    assert_eq!(
        edited_words(
            &said("Give back failure with 1."),
            &said("Give back (failure with 1).")
        ),
        Some(Vec::new())
    );
    assert_eq!(
        edited_words(&said("Say 1 plus 2."), &said("Say 3 plus 4.")),
        None
    );
    assert_eq!(edited_words(&said("Say 1."), &said("Say (1.")), None);
}

#[test]
fn the_scanner_matches_each_note_to_its_own_occurrence() {
    let procedures = [(words("check"), true), (words("check age"), false)];
    let scanned = |sentence: &str| scan(&words(sentence), &procedures);
    assert_eq!(
        procedure_name(&words("To check using n (number), giving text:")),
        Some(words("check"))
    );
    assert_eq!(
        procedure_name(&words("To fetch name, giving text:")),
        Some(words("fetch name"))
    );
    assert_eq!(procedure_name(&words("To ping:")), Some(words("ping")));
    assert_eq!(procedure_name(&words("Let the x be 1.")), None);
    assert_eq!(
        scanned("Give back ( failure with \"x\" ).").bracketed_failures,
        1
    );
    assert_eq!(
        scanned("Say \"Give back (failure with\".").bracketed_failures,
        0
    );
    let results = |sentence: &str| scanned(sentence).unnoted_results;
    assert_eq!(results("Say the result of check using 1."), 1);
    assert_eq!(results("Say the result of check age using 1."), 0);
    assert_eq!(
        results("Say the result of check using 1 (stopping on failure)."),
        0
    );
    assert_eq!(
        results(
            "If the result of check using 1 is the result of check using 2 (stopping on failure), stop."
        ),
        1
    );
    assert_eq!(
        results(
            "Say (the result of check using 1) plus the result of check using 2 (stopping on failure)."
        ),
        1
    );
    assert_eq!(
        results("Say the outcome of check using 1 (stopping on failure)."),
        0
    );
    let divisions = |sentence: &str| scanned(sentence).unnoted_divisions;
    assert_eq!(
        divisions("Say 7 divided by 2 (the remainder is dropped)."),
        0
    );
    assert_eq!(
        divisions("Say 7 divided by 2 (the remainder is dropped) plus 8 divided by 2."),
        1
    );
    assert_eq!(
        divisions("Say 7 divided by 2 plus 8 divided by 2 (the remainder is dropped)."),
        1
    );
    assert_eq!(
        divisions("Say the remainder of (7 divided by 2) divided by 2."),
        1
    );
    assert_eq!(divisions("Say the remainder of 7 divided by 2."), 0);
    assert_eq!(
        divisions(
            "If 1.0 is less than 1.0 divided by 0.0 (1.0 divided by 0.0 is not included), stop."
        ),
        1
    );
}

#[test]
fn each_old_form_is_refused_with_its_pinned_code() {
    for (name, code) in OLD_FORM_REFUSALS {
        let pap = cases_dir().join(format!("{name}.pap"));
        assert!(pap.exists(), "{name}: the case is missing");
        let case = cases()
            .into_iter()
            .find(|case| case.name == name)
            .unwrap_or_else(|| panic!("{name}: the case has no expectation"));
        assert_eq!(
            case.tagged("expect:"),
            ["refuse"],
            "{name}: not a refuse case"
        );
        let diagnostic = case.tagged("diagnostic:");
        assert!(
            diagnostic
                .first()
                .is_some_and(|d| d.starts_with(&format!("{code} "))),
            "{name}: its diagnostic line lost {code}: {diagnostic:?}"
        );
        let refusal = pappaya_english::check(&one_file(&format!("{name}.pap"), read(&pap)))
            .err()
            .unwrap_or_else(|| panic!("{name}: accepted"));
        assert_eq!(refusal.code(), code, "{name}");
    }
}

fn behaviour(english: &str) -> Behaviour {
    let files = one_file("flip.pap", english.to_string());
    if let Err(refusal) = pappaya_english::check(&files) {
        return Behaviour::Refused(refusal.code().to_string());
    }
    let scratch = Scratch::new();
    scratch.file("flip.pap", english);
    let ran = Command::new(env!("CARGO_BIN_EXE_pappaya"))
        .args(["run", "flip.pap"])
        .current_dir(scratch.dir())
        .output()
        .expect("pappaya runs");
    Behaviour::Ran {
        status: ran.status.code(),
        stdout: text(&ran.stdout),
        stderr: text(&ran.stderr),
    }
}

fn words(english: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut chars = english.chars().peekable();
    while let Some(c) = chars.next() {
        let ends_a_sentence = c == '.' && chars.peek().is_none_or(|next| next.is_whitespace());
        let alone = !quoted && (matches!(c, '(' | ')' | ',' | ':') || ends_a_sentence);
        if (c.is_whitespace() && !quoted) || alone {
            if !word.is_empty() {
                out.push(std::mem::take(&mut word).to_lowercase());
            }
            if alone {
                out.push(c.to_string());
            }
            continue;
        }
        if c == '"' {
            quoted = !quoted;
        }
        word.push(c);
    }
    if !word.is_empty() {
        out.push(word.to_lowercase());
    }
    out
}

fn edited_words(before: &[String], after: &[String]) -> Option<Vec<String>> {
    if before.len() == after.len() {
        let changed: Vec<usize> = (0..before.len())
            .filter(|&i| before[i] != after[i])
            .collect();
        return match changed.as_slice() {
            [i] if before[*i] != "(" && before[*i] != ")" => {
                Some(vec![before[*i].clone(), after[*i].clone()])
            }
            _ => None,
        };
    }
    let (short, long) = if before.len() < after.len() {
        (before, after)
    } else {
        (after, before)
    };
    let brackets: Vec<usize> = (0..long.len())
        .filter(|&i| long[i] == "(" || long[i] == ")")
        .collect();
    let removable = |a: usize, b: usize| {
        let rest: Vec<&String> = long
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != a && *i != b)
            .map(|(_, w)| w)
            .collect();
        long[a] == "(" && long[b] == ")" && rest.iter().copied().eq(short.iter())
    };
    let one_pair = long.len() == short.len() + 2
        && brackets
            .iter()
            .any(|&a| brackets.iter().any(|&b| a < b && removable(a, b)));
    one_pair.then(Vec::new)
}

fn said_words(english: &str) -> Vec<String> {
    let program = pappaya_english::read(&one_file("flip.pap", english.to_string()))
        .expect("an accepted program reads");
    words(&say_back(&program).join("\n"))
}

fn ran(status: i32, stdout: &str, stderr: &str) -> Behaviour {
    Behaviour::Ran {
        status: Some(status),
        stdout: stdout.to_string(),
        stderr: stderr.to_string(),
    }
}

fn refused(code: &str) -> Behaviour {
    Behaviour::Refused(code.to_string())
}

fn said(english: &str) -> String {
    let program = pappaya_english::read(&one_file("flip.pap", english.to_string()))
        .expect("an accepted program reads");
    say_back(&program).join("\n") + "\n"
}

fn is_term(word: &str) -> bool {
    word.starts_with('"') || word.parse::<f64>().is_ok()
}

fn flips() -> Vec<Flip> {
    let in_run = |step: &str| format!("{CHECK}{RUN_HEAD}1. {step}\n{RUN_TAIL}");
    let failing_at = |limit: &str| {
        CHECK.replace("is 12,", &format!("is {limit},"))
            + RUN_HEAD
            + "1. Let the v be the result of check using 12 (stopping on failure).\n"
            + RUN_TAIL
    };
    let nested = |step: &str| format!("{NESTED}1. {step}\n{NESTED_TAIL}");
    let flip = |before: String, after: String, behaviours, shows| Flip {
        before,
        after,
        behaviours,
        shows,
    };
    let line = |text: &str| format!("{text}\n");
    let stopping = "(stopping on failure)";
    let dropped = "(the remainder is dropped)";
    vec![
        flip(
            in_run("Let the v be the result of check using 12."),
            in_run("Let the v be the outcome of check using 12."),
            [refused("G0009"), ran(0, "carried on\n", "")],
            ["", "the outcome of check using 12."],
        ),
        flip(
            in_run("Let the v be the result of check using 12 (stopping on failure)."),
            in_run("Let the v be the outcome of check using 12 (stopping on failure)."),
            [ran(1, "", "error: twelve\n"), refused("G0003")],
            [stopping, ""],
        ),
        flip(
            failing_at("12"),
            failing_at("13"),
            [ran(1, "", "error: twelve\n"), ran(0, "carried on\n", "")],
            [stopping, stopping],
        ),
        flip(
            nested("Give back failure with \"x\"."),
            nested("Give back (failure with \"x\")."),
            [ran(0, "x\n", ""), refused("G0003")],
            ["Give back failure with \"x\".", ""],
        ),
        flip(
            line("Say 7 divided by 2 (the remainder is dropped)."),
            line("Say 7 divided by 2 (the remainder is kept)."),
            [ran(0, "3\n", ""), refused("G0003")],
            [dropped, ""],
        ),
        flip(
            line("Say 7 divided by 2 (the remainder is dropped)."),
            line("Say 8 divided by 2 (the remainder is dropped)."),
            [ran(0, "3\n", ""), ran(0, "4\n", "")],
            [dropped, dropped],
        ),
        flip(
            line("Say the item at position 1 in (a list of 10, 20 and 30) (counting from 0)."),
            line("Say the item at position 1 in (a list of 10, 20 and 30) (counting from 1)."),
            [ran(0, "20\n", ""), refused("G0003")],
            ["(counting from 0)", ""],
        ),
        flip(
            line("For each i from 1 to 3, say i."),
            line("For each i from 4 to 3, say i."),
            [ran(0, "1\n2\n3\n", ""), ran(0, "", "")],
            [
                "(both ends included and worked out once)",
                "(nothing runs because 4 is more than 3)",
            ],
        ),
    ]
}

#[test]
fn no_one_word_or_one_bracket_change_alters_behaviour_without_a_visible_difference() {
    let mut problems = Vec::new();
    for flip in flips() {
        let edit = edited_words(&words(&flip.before), &words(&flip.after)).unwrap_or_else(|| {
            panic!(
                "not one word or one bracket apart:\n{}\n{}",
                flip.before, flip.after
            )
        });
        let found = [behaviour(&flip.before), behaviour(&flip.after)];
        let both_ran = found.iter().all(|b| matches!(b, Behaviour::Ran { .. }));
        if both_ran && found[0] != found[1] {
            let term = !edit.is_empty() && edit.iter().all(|w| is_term(w));
            let unseen = |said: Vec<String>| -> Vec<String> {
                said.into_iter()
                    .filter(|w| term || (w != "(" && w != ")" && !edit.contains(w)))
                    .collect()
            };
            if unseen(said_words(&flip.before)) == unseen(said_words(&flip.after)) {
                problems.push(format!(
                    "behaviour changes and the say-back shows only the edit:\n{}\n{}",
                    flip.before, flip.after
                ));
            }
        }
        if found != flip.behaviours {
            problems.push(format!(
                "{}\n{}\nbehave as {found:?}, not {:?}",
                flip.before, flip.after, flip.behaviours
            ));
        }
        for ((side, behaved), shows) in [&flip.before, &flip.after]
            .iter()
            .zip(&found)
            .zip(flip.shows)
        {
            if matches!(behaved, Behaviour::Ran { .. }) && !said(side).contains(shows) {
                problems.push(format!("the say-back of\n{side}\nholds no `{shows}`"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n\n"));
}

#[test]
fn a_call_that_stops_and_one_that_carries_on_are_said_as_written_and_apart() {
    let program = |statement: &str| {
        format!(
            "{CHECK}The program gives back nothing or failure of text.\n{statement}\nSay \"carried on\".\n"
        )
    };
    let stopping = program("Work out the result of check using 12 (stopping on failure).");
    let carrying_on = program("Work out the outcome of check using 12.");
    assert_eq!(behaviour(&stopping), ran(1, "", "error: twelve\n"));
    assert_eq!(behaviour(&carrying_on), ran(0, "carried on\n", ""));
    assert_eq!(said(&stopping), stopping);
    assert_eq!(said(&carrying_on), carrying_on);
}
