mod command;
mod common;

use std::cell::Cell;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use common::{Scratch, text};
use pappaya_cli::commands::Wanted;
use pappaya_cli::diagnostics::Form;
use pappaya_cli::english::{self, Core};
use pappaya_english::SourceFile;
use pappaya_fixtures::clutter::is_local_clutter;
use pappaya_interp::MemoryHost;
use pappaya_rust::build::{CACHE_VARIABLE, Rustc};
use pappaya_syntax::ast::Program;

const ACCEPTED: &str = "sum";
const REFUSED: &str = "sum-refused";
const PROGRAM: &str = "pap";
const EXPECTED: &str = "expect";
const FOLDER_README: &str = "README.md";
const REFUSAL_STATUS: i32 = 3;

const EXPECT: &str = "expect";
const OUTPUT: &str = "output";
const DIAGNOSTIC: &str = "diagnostic";
const STATUS: &str = "status";
const KEYS: [&str; 4] = [EXPECT, OUTPUT, DIAGNOSTIC, STATUS];
const ACCEPT: &str = "accept";
const REFUSE: &str = "refuse";

#[derive(Debug, PartialEq)]
struct Place {
    file: String,
    line: u32,
    column: u32,
}

#[derive(Debug, PartialEq)]
struct Diagnostic {
    code: String,
    rule: String,
    at: String,
    sentence: u32,
    place: Place,
    text: String,
}

#[derive(Debug, PartialEq)]
enum Expected {
    Accept { output: Vec<String>, status: i32 },
    Refuse { diagnostic: Diagnostic, status: i32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Field {
    Code,
    Rule,
    At,
    Sentence,
    File,
    Line,
    Column,
    Place,
    Text,
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Field::Code => "code",
            Field::Rule => "rule",
            Field::At => "at",
            Field::Sentence => "sentence",
            Field::File => "file",
            Field::Line => "line",
            Field::Column => "column",
            Field::Place => "place",
            Field::Text => "text",
        }
    }
}

const PLACE_FIELDS: &[Field] = &[Field::File, Field::Line, Field::Column];

struct Lacks(&'static [Field]);

#[derive(Debug, PartialEq)]
enum Problem {
    NotAKeyAndValue(String),
    UnknownKey(String),
    Missing(&'static str),
    Duplicate(&'static str),
    Misplaced {
        key: &'static str,
        outcome: &'static str,
    },
    StatusNotANumber(String),
    UnknownOutcome(String),
    DiagnosticLacks(&'static [Field]),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::NotAKeyAndValue(line) => {
                write!(f, "`{line}` is not a key, `: ` and a value")
            }
            Problem::UnknownKey(line) => write!(f, "`{line}` is not a known line"),
            Problem::Missing(key) => write!(f, "no `{key}` line"),
            Problem::Duplicate(key) => write!(f, "more than one `{key}` line"),
            Problem::Misplaced { key, outcome } => {
                write!(f, "`{key}` does not apply to `{outcome}`")
            }
            Problem::StatusNotANumber(value) => write!(f, "`status` is `{value}`, not a number"),
            Problem::UnknownOutcome(outcome) => {
                write!(f, "`expect` is `{outcome}`, not accept or refuse")
            }
            Problem::DiagnosticLacks(fields) => {
                let named: Vec<String> = fields
                    .iter()
                    .map(|field| format!("`{}`", field.name()))
                    .collect();
                write!(f, "the `diagnostic` line has no {}", named.join(", "))
            }
        }
    }
}

#[derive(Debug, PartialEq)]
struct Outcome {
    stdout: String,
    stderr: String,
    status: i32,
}

#[derive(Debug)]
struct Difference {
    field: &'static str,
    got: String,
    want: String,
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` differs: got {}, want {}",
            self.field, self.got, self.want
        )
    }
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/chapter-one")
}

fn fixture_text(name: &str, extension: &str) -> String {
    let file = fixtures().join(format!("{name}.{extension}"));
    fs::read_to_string(&file).unwrap_or_else(|e| panic!("cannot read {}: {e}", file.display()))
}

fn values<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    text.lines()
        .filter_map(|line| line.split_once(": "))
        .filter(|(found, _)| *found == key)
        .map(|(_, value)| value)
        .collect()
}

fn single<'a>(text: &'a str, key: &'static str) -> Result<&'a str, Problem> {
    match values(text, key).as_slice() {
        [value] => Ok(value),
        [] => Err(Problem::Missing(key)),
        _ => Err(Problem::Duplicate(key)),
    }
}

fn line_shapes(text: &str) -> Result<(), Problem> {
    for line in text.lines() {
        let Some((key, _)) = line.split_once(": ") else {
            return Err(Problem::NotAKeyAndValue(line.to_string()));
        };
        if !KEYS.contains(&key) {
            return Err(Problem::UnknownKey(line.to_string()));
        }
    }
    Ok(())
}

fn ensure_absent(text: &str, key: &'static str, outcome: &'static str) -> Result<(), Problem> {
    if values(text, key).is_empty() {
        Ok(())
    } else {
        Err(Problem::Misplaced { key, outcome })
    }
}

fn is_code(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars.as_str().len() == 4
        && chars.all(|c| c.is_ascii_digit())
}

fn canonical(digits: &str) -> Option<u32> {
    digits
        .parse::<u32>()
        .ok()
        .filter(|value| value.to_string() == digits)
}

fn number(part: Option<&str>, field: &'static [Field]) -> Result<u32, Lacks> {
    part.and_then(canonical).ok_or(Lacks(field))
}

fn parse_place(place: &str) -> Result<Place, Lacks> {
    let mut parts = place.split(':');
    let file = parts
        .next()
        .filter(|file| !file.is_empty())
        .ok_or(Lacks(&[Field::File]))?;
    let line = number(parts.next(), &[Field::Line])?;
    let column = number(parts.next(), &[Field::Column])?;
    match parts.next() {
        Some(_) => Err(Lacks(&[Field::Place])),
        None => Ok(Place {
            file: file.to_string(),
            line,
            column,
        }),
    }
}

fn parse_sentence(after: &str) -> Result<(u32, &str), Lacks> {
    let digits = after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number, rest) = after.split_at(digits);
    let sentence = canonical(number).ok_or(Lacks(&[Field::Sentence]))?;
    Ok((sentence, rest))
}

fn parse_diagnostic(heading: &str) -> Result<Diagnostic, Lacks> {
    let code = heading
        .split(' ')
        .next()
        .filter(|word| is_code(word))
        .ok_or(Lacks(&[Field::Code]))?;
    let (rule, rest) = heading[code.len()..]
        .strip_prefix(" (")
        .and_then(|inside| inside.split_once(')'))
        .filter(|(rule, _)| !rule.is_empty())
        .ok_or(Lacks(&[Field::Rule]))?;
    let rest = rest.strip_prefix(" at ").ok_or(Lacks(&[Field::At]))?;
    let (at, after) = rest
        .split_once(", sentence ")
        .ok_or(Lacks(&[Field::Sentence]))?;
    if at.is_empty() {
        return Err(Lacks(&[Field::At]));
    }
    let (sentence, rest) = parse_sentence(after)?;
    let (place, text) = rest
        .strip_prefix(" (")
        .and_then(|inside| inside.split_once("): "))
        .ok_or(Lacks(PLACE_FIELDS))?;
    Ok(Diagnostic {
        code: code.to_string(),
        rule: rule.to_string(),
        at: at.to_string(),
        sentence,
        place: parse_place(place)?,
        text: text.to_string(),
    })
}

fn read_expected(text: &str) -> Result<Expected, Problem> {
    line_shapes(text)?;
    let status = single(text, STATUS)?;
    let status: i32 = status
        .parse()
        .map_err(|_| Problem::StatusNotANumber(status.to_string()))?;
    match single(text, EXPECT)? {
        ACCEPT => {
            ensure_absent(text, DIAGNOSTIC, ACCEPT)?;
            let output: Vec<String> = values(text, OUTPUT).into_iter().map(String::from).collect();
            if output.is_empty() {
                return Err(Problem::Missing(OUTPUT));
            }
            Ok(Expected::Accept { output, status })
        }
        REFUSE => {
            ensure_absent(text, OUTPUT, REFUSE)?;
            let heading = single(text, DIAGNOSTIC)?;
            let diagnostic = parse_diagnostic(heading)
                .map_err(|Lacks(fields)| Problem::DiagnosticLacks(fields))?;
            Ok(Expected::Refuse { diagnostic, status })
        }
        other => Err(Problem::UnknownOutcome(other.to_string())),
    }
}

fn expected(name: &str) -> Expected {
    read_expected(&fixture_text(name, EXPECTED))
        .unwrap_or_else(|problem| panic!("{name}.{EXPECTED}: {problem}"))
}

fn shared_cache() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache")
}

fn outcome(command: &mut Command, what: &str) -> Outcome {
    let out = command.output().expect("it starts");
    let status = out
        .status
        .code()
        .unwrap_or_else(|| panic!("{what} ended with no exit status: {}", out.status));
    Outcome {
        stdout: text(&out.stdout),
        stderr: text(&out.stderr),
        status,
    }
}

fn pappaya_in(scratch: &Scratch, command: &str, name: &str, cache: &Path) -> Outcome {
    let program = format!("{name}.{PROGRAM}");
    scratch.file(&program, &fixture_text(name, PROGRAM));
    outcome(
        command::pappaya()
            .current_dir(scratch.dir())
            .env(CACHE_VARIABLE, cache)
            .arg(command)
            .arg(&program),
        &format!("pappaya {command} {program}"),
    )
}

fn pappaya(command: &str, name: &str) -> Outcome {
    pappaya_in(&Scratch::new(), command, name, &shared_cache())
}

fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("a scratch folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

fn differ(field: &'static str, got: impl fmt::Debug, want: impl fmt::Debug) -> Difference {
    Difference {
        field,
        got: format!("{got:?}"),
        want: format!("{want:?}"),
    }
}

fn status_differences(got: i32, want: i32) -> Vec<Difference> {
    (got != want)
        .then(|| differ(STATUS, got, want))
        .into_iter()
        .collect()
}

fn accept_differences(output: &[String], status: i32, got: &Outcome) -> Vec<Difference> {
    let want_stdout = output.join("\n") + "\n";
    let mut found = status_differences(got.status, status);
    if got.stdout != want_stdout {
        found.push(differ(OUTPUT, &got.stdout, &want_stdout));
    }
    if !got.stderr.is_empty() {
        found.push(differ("error", &got.stderr, ""));
    }
    found
}

fn heading_differences(seen: &Diagnostic, want: &Diagnostic) -> Vec<Difference> {
    [
        (Field::Code, seen.code.clone(), want.code.clone()),
        (Field::Rule, seen.rule.clone(), want.rule.clone()),
        (Field::At, seen.at.clone(), want.at.clone()),
        (
            Field::Sentence,
            seen.sentence.to_string(),
            want.sentence.to_string(),
        ),
        (
            Field::File,
            seen.place.file.clone(),
            want.place.file.clone(),
        ),
        (
            Field::Line,
            seen.place.line.to_string(),
            want.place.line.to_string(),
        ),
        (
            Field::Column,
            seen.place.column.to_string(),
            want.place.column.to_string(),
        ),
        (Field::Text, seen.text.clone(), want.text.clone()),
    ]
    .into_iter()
    .filter(|(_, got, want)| got != want)
    .map(|(field, got, want)| differ(field.name(), got, want))
    .collect()
}

fn refuse_differences(want: &Diagnostic, status: i32, got: &Outcome) -> Vec<Difference> {
    let mut found = status_differences(got.status, status);
    if !got.stdout.is_empty() {
        found.push(differ(OUTPUT, &got.stdout, ""));
    }
    let first_line = got.stderr.lines().next().unwrap_or_default();
    match parse_diagnostic(first_line) {
        Ok(seen) => found.extend(heading_differences(&seen, want)),
        Err(_) => found.push(differ(DIAGNOSTIC, first_line, want)),
    }
    found
}

fn differences(want: &Expected, got: &Outcome) -> Vec<Difference> {
    match want {
        Expected::Accept { output, status } => accept_differences(output, *status, got),
        Expected::Refuse { diagnostic, status } => refuse_differences(diagnostic, *status, got),
    }
}

fn fields_of(found: &[Difference]) -> Vec<&'static str> {
    found.iter().map(|difference| difference.field).collect()
}

fn assert_matches(command: &str, name: &str, want: &Expected) {
    let found = differences(want, &pappaya(command, name));
    let report: Vec<String> = found.iter().map(Difference::to_string).collect();
    assert!(
        found.is_empty(),
        "pappaya {command} {name}.{PROGRAM}:\n{}",
        report.join("\n")
    );
}

#[test]
fn the_sum_runs_as_its_expected_file_says() {
    let want = expected(ACCEPTED);
    assert_eq!(
        want,
        Expected::Accept {
            output: vec!["55".to_string()],
            status: 0
        }
    );
    assert_matches("run", ACCEPTED, &want);
}

#[test]
fn the_refused_sum_is_refused_by_check_as_its_expected_file_says() {
    let want = expected(REFUSED);
    let Expected::Refuse { diagnostic, status } = &want else {
        panic!("{REFUSED}.{EXPECTED} expects a refusal");
    };
    assert_eq!(*status, REFUSAL_STATUS);
    assert_eq!(diagnostic.code, "G0005");
    assert_eq!(diagnostic.sentence, 3);
    assert_eq!(
        diagnostic.place,
        Place {
            file: format!("{REFUSED}.{PROGRAM}"),
            line: 3,
            column: 1
        }
    );
    assert_matches("check", REFUSED, &want);
}

#[test]
fn the_refused_sum_is_refused_alike_by_run_and_build() {
    let want = expected(REFUSED);
    let checked = pappaya("check", REFUSED);
    let cache = Scratch::new();
    for command in ["run", "build"] {
        let folder = Scratch::new();
        let got = pappaya_in(&folder, command, REFUSED, cache.dir());
        assert_eq!(
            fields_of(&differences(&want, &got)),
            Vec::<&str>::new(),
            "pappaya {command}"
        );
        assert_eq!(got, checked, "pappaya {command}");
        assert_eq!(
            names_in(folder.dir()),
            vec![format!("{REFUSED}.{PROGRAM}")],
            "pappaya {command}"
        );
    }
    assert_eq!(names_in(cache.dir()), Vec::<String>::new());
}

#[test]
fn the_sum_builds_into_a_program_that_runs_as_its_expected_file_says() {
    let program_folder = Scratch::new();
    let built = pappaya_in(&program_folder, "build", ACCEPTED, &shared_cache());
    assert_eq!(
        (built.status, built.stdout.as_str(), built.stderr.as_str()),
        (0, "", "")
    );
    let run_folder = Scratch::new();
    let run = outcome(
        command::pappaya()
            .current_dir(run_folder.dir())
            .arg("run")
            .arg(program_folder.dir().join(format!("{ACCEPTED}.{PROGRAM}"))),
        "pappaya run",
    );
    let native_folder = Scratch::new();
    let binary = program_folder
        .dir()
        .join(format!("{ACCEPTED}{}", std::env::consts::EXE_SUFFIX));
    let native = outcome(
        command::colourless(Command::new(binary)).current_dir(native_folder.dir()),
        "the built sum",
    );
    assert_eq!(
        fields_of(&differences(&expected(ACCEPTED), &native)),
        Vec::<&str>::new()
    );
    assert_eq!(native, run);
    assert_eq!(names_in(native_folder.dir()), Vec::<String>::new());
    assert_eq!(names_in(run_folder.dir()), Vec::<String>::new());
}

fn counted<T>(command: impl FnOnce(Core<'_>) -> T) -> (T, usize) {
    let calls = Cell::new(0);
    let counting = |program: &Program| {
        calls.set(calls.get() + 1);
        pappaya_check::check(program)
    };
    let done = command(&counting);
    (done, calls.get())
}

#[test]
fn the_core_checker_runs_once_per_command_on_the_sum() {
    let scratch = Scratch::new();
    let name = format!("{ACCEPTED}.{PROGRAM}");
    let text = fixture_text(ACCEPTED, PROGRAM);
    let program = scratch.file(&name, &text);
    let files = [SourceFile { name, text }];
    let checked = counted(|core| english::check_command(&files, false, Form::Text, core));
    assert_eq!(checked, (ExitCode::SUCCESS, 1), "check");
    let mut host = MemoryHost::default();
    let ran = counted(|core| english::run_english(&files, &mut host, &mut Vec::new(), core));
    assert_eq!((ran, host.stdout.as_str()), ((0, 1), "55\n"), "run");
    let binary = scratch.dir().join("built-sum");
    let cache = shared_cache();
    let wanted = Wanted {
        output: Some(&binary),
        emit_rust: None,
        cache: Some(&cache),
        rustc: Rustc::Pinned,
        form: Form::Text,
    };
    let built = counted(|core| english::build_command(&program, &wanted, core));
    assert_eq!(built, (ExitCode::SUCCESS, 1), "build");
    let native = outcome(&mut Command::new(binary), "the built sum");
    assert_eq!(native.stdout, "55\n");
}

#[test]
fn check_accepts_the_sum_silently() {
    let got = pappaya("check", ACCEPTED);
    assert_eq!(
        (got.status, got.stdout.as_str(), got.stderr.as_str()),
        (0, "", "")
    );
}

#[test]
fn a_fixture_missing_a_field_is_refused_naming_it() {
    for (name, removed) in [
        (ACCEPTED, OUTPUT),
        (ACCEPTED, STATUS),
        (ACCEPTED, EXPECT),
        (REFUSED, DIAGNOSTIC),
        (REFUSED, STATUS),
        (REFUSED, EXPECT),
    ] {
        let text: String = fixture_text(name, EXPECTED)
            .lines()
            .filter(|line| !line.starts_with(&format!("{removed}:")))
            .map(|line| format!("{line}\n"))
            .collect();
        assert_eq!(
            read_expected(&text),
            Err(Problem::Missing(removed)),
            "{name}"
        );
    }
}

fn refused_with(text: &str) -> Problem {
    read_expected(text).expect_err(text)
}

fn refusal_heading() -> String {
    values(&fixture_text(REFUSED, EXPECTED), DIAGNOSTIC)[0].to_string()
}

fn assert_heading_refused(broken: &str, fields: &'static [Field]) {
    let problem = refused_with(&format!(
        "expect: refuse\ndiagnostic: {broken}\nstatus: 3\n"
    ));
    assert_eq!(problem, Problem::DiagnosticLacks(fields), "{broken}");
}

#[test]
fn a_diagnostic_without_its_code_is_refused() {
    assert_heading_refused(&refusal_heading().replacen("G0005", "", 1), &[Field::Code]);
}

#[test]
fn a_diagnostic_without_its_rule_or_where_it_is_is_refused() {
    let heading = refusal_heading();
    assert_heading_refused(&heading.replacen(" (E4)", "", 1), &[Field::Rule]);
    assert_heading_refused(&heading.replacen("(E4)", "()", 1), &[Field::Rule]);
    assert_heading_refused(
        &heading.replacen(" at sum-refused.pap", "", 1),
        &[Field::At],
    );
    assert_heading_refused(
        &heading.replacen("at sum-refused.pap", "at ", 1),
        &[Field::At],
    );
}

#[test]
fn a_diagnostic_without_its_sentence_number_is_refused() {
    let heading = refusal_heading();
    assert_heading_refused(&heading.replacen(", sentence 3", "", 1), &[Field::Sentence]);
    assert_heading_refused(
        &heading.replacen("sentence 3", "sentence three", 1),
        &[Field::Sentence],
    );
}

#[test]
fn a_diagnostic_without_its_place_is_refused_naming_file_line_and_column() {
    assert_heading_refused(
        &refusal_heading().replacen("(sum-refused.pap:3:1)", "", 1),
        PLACE_FIELDS,
    );
}

#[test]
fn a_diagnostic_without_its_file_is_refused() {
    assert_heading_refused(
        &refusal_heading().replacen("(sum-refused.pap:3:1)", "(:3:1)", 1),
        &[Field::File],
    );
}

#[test]
fn a_diagnostic_without_its_line_is_refused() {
    let heading = refusal_heading();
    assert_heading_refused(&heading.replacen(":3:1)", ")", 1), &[Field::Line]);
    assert_heading_refused(&heading.replacen(":3:1)", "::1)", 1), &[Field::Line]);
}

#[test]
fn a_diagnostic_without_its_column_is_refused() {
    let heading = refusal_heading();
    assert_heading_refused(&heading.replacen(":3:1)", ":3)", 1), &[Field::Column]);
    assert_heading_refused(&heading.replacen(":3:1)", ":3:)", 1), &[Field::Column]);
}

#[test]
fn a_number_in_a_diagnostic_must_be_written_plainly() {
    let heading = refusal_heading();
    assert_heading_refused(
        &heading.replacen("sentence 3", "sentence 03", 1),
        &[Field::Sentence],
    );
    let line: &'static [Field] = &[Field::Line];
    let column: &'static [Field] = &[Field::Column];
    for (place, fields) in [
        (":+3:1)", line),
        (":03:1)", line),
        (":3:+1)", column),
        (":3:01)", column),
    ] {
        assert_heading_refused(&heading.replacen(":3:1)", place, 1), fields);
    }
}

fn refusal_with_heading(heading: &str) -> Outcome {
    Outcome {
        stdout: String::new(),
        stderr: format!("{heading}\n  a message\n\n"),
        status: REFUSAL_STATUS,
    }
}

#[test]
fn a_heading_that_differs_in_its_file_or_spells_a_number_otherwise_fails() {
    let refused = expected(REFUSED);
    let heading = refusal_heading();
    assert_eq!(
        fields_of(&differences(&refused, &refusal_with_heading(&heading))),
        Vec::<&str>::new()
    );
    let moved = heading.replacen("(sum-refused.pap:3:1)", "(sum.pap:3:1)", 1);
    assert_eq!(
        fields_of(&differences(&refused, &refusal_with_heading(&moved))),
        ["file"]
    );
    for respelled in [
        heading.replacen("sentence 3", "sentence 03", 1),
        heading.replacen(":3:1)", ":+3:01)", 1),
    ] {
        assert_eq!(
            fields_of(&differences(&refused, &refusal_with_heading(&respelled))),
            [DIAGNOSTIC],
            "{respelled}"
        );
    }
}

#[test]
fn a_line_without_a_colon_and_a_space_is_refused() {
    let text = fixture_text(ACCEPTED, EXPECTED).replace("output: 55", "output:55");
    assert_eq!(
        refused_with(&text),
        Problem::NotAKeyAndValue("output:55".to_string())
    );
}

#[test]
fn an_unknown_line_or_a_second_status_is_refused() {
    let text = fixture_text(ACCEPTED, EXPECTED);
    for (extra, problem) in [
        (
            "message: no",
            Problem::UnknownKey("message: no".to_string()),
        ),
        ("prose", Problem::NotAKeyAndValue("prose".to_string())),
        ("status: 0", Problem::Duplicate(STATUS)),
        ("expect: accept", Problem::Duplicate(EXPECT)),
    ] {
        assert_eq!(
            refused_with(&format!("{text}{extra}\n")),
            problem,
            "{extra}"
        );
    }
}

#[test]
fn a_second_diagnostic_is_refused() {
    let text = fixture_text(REFUSED, EXPECTED);
    assert_eq!(
        refused_with(&format!("{text}diagnostic: {}\n", refusal_heading())),
        Problem::Duplicate(DIAGNOSTIC)
    );
}

#[test]
fn output_on_a_refusal_is_refused() {
    let text = fixture_text(REFUSED, EXPECTED);
    assert_eq!(
        refused_with(&format!("{text}output: 55\n")),
        Problem::Misplaced {
            key: OUTPUT,
            outcome: REFUSE
        }
    );
}

#[test]
fn a_diagnostic_on_an_accept_is_refused() {
    let text = fixture_text(ACCEPTED, EXPECTED);
    assert_eq!(
        refused_with(&format!("{text}diagnostic: {}\n", refusal_heading())),
        Problem::Misplaced {
            key: DIAGNOSTIC,
            outcome: ACCEPT
        }
    );
}

#[test]
fn every_differing_field_is_named() {
    let accepted = expected(ACCEPTED);
    let wrong_run = Outcome {
        stdout: "56\n".to_string(),
        stderr: "noise\n".to_string(),
        status: 1,
    };
    assert_eq!(
        fields_of(&differences(&accepted, &wrong_run)),
        [STATUS, OUTPUT, "error"]
    );
    let refused = expected(REFUSED);
    let wrong_refusal = Outcome {
        stdout: String::new(),
        stderr: "G0001 (E5) at sum.pap, sentence 2 (sum-refused.pap:2:4): x\n".to_string(),
        status: REFUSAL_STATUS,
    };
    assert_eq!(
        fields_of(&differences(&refused, &wrong_refusal)),
        ["code", "rule", "at", "sentence", "line", "column", "text"]
    );
    let unreadable = Outcome {
        stdout: String::new(),
        stderr: "not a refusal\n".to_string(),
        status: REFUSAL_STATUS,
    };
    assert_eq!(fields_of(&differences(&refused, &unreadable)), [DIAGNOSTIC]);
}

fn partner(name: &str) -> Option<String> {
    let (stem, extension) = name.rsplit_once('.')?;
    match extension {
        PROGRAM => Some(format!("{stem}.{EXPECTED}")),
        EXPECTED => Some(format!("{stem}.{PROGRAM}")),
        _ => None,
    }
}

fn strays(names: &[String]) -> Vec<String> {
    names
        .iter()
        .filter(|name| {
            name.as_str() != FOLDER_README
                && !is_local_clutter(name, false)
                && partner(name).is_none_or(|other| !names.contains(&other))
        })
        .cloned()
        .collect()
}

#[test]
fn every_program_has_its_expected_file_and_nothing_else_is_here() {
    let mut names: Vec<String> = fs::read_dir(fixtures())
        .expect("the chapter one folder")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    let strays = strays(&names);
    assert!(strays.is_empty(), "entries without a partner: {strays:?}");
}

#[test]
fn an_unpaired_fixture_is_a_stray_even_when_hidden() {
    let names = [
        "README.md",
        ".DS_Store",
        "sum.pap",
        "sum.expect",
        ".paired.pap",
        ".paired.expect",
        ".orphan.pap",
        ".orphan.expect.bak",
        "lone.expect",
        "notes.txt",
    ]
    .map(String::from);
    assert_eq!(
        strays(&names),
        [
            ".orphan.pap",
            ".orphan.expect.bak",
            "lone.expect",
            "notes.txt"
        ]
    );
}
