mod command;
mod common;
mod digest;
pub mod markdown;
mod page_claims;

use common::{Scratch, text};
use markdown::{Block, CodeBlock, Document, block, parse};
use page_claims::{OBSOLETE, public_page, refuted};
use pappaya_cli::conformance::unescape;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const WORKED_CASE: &str = "spec/english-conformance/e16-worked-program";
const REFUSED_FOLDER: &str = "conformance/r7-match";
const REFUSED_FILE: &str = "missing-option.papx";

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    fs::read_to_string(repo().join(path)).unwrap_or_else(|e| panic!("cannot read {path}: {e}"))
}

struct WorkedCase {
    english: String,
    strict: String,
    input: String,
    output: String,
    error: String,
    status: i32,
}

fn field_values(expect: &str, key: &str) -> Vec<String> {
    let bare = format!("{key}:");
    let spaced = format!("{key}: ");
    expect
        .lines()
        .filter_map(|line| {
            if line == bare {
                Some(String::new())
            } else {
                line.strip_prefix(&spaced).map(str::to_owned)
            }
        })
        .collect()
}

fn as_lines(values: Vec<String>) -> String {
    values.into_iter().map(|line| line + "\n").collect()
}

fn single_value(expect: &str, key: &str) -> Result<Option<String>, String> {
    match field_values(expect, key).as_slice() {
        [] => Ok(None),
        [value] => Ok(Some(value.clone())),
        values => Err(format!("`{key}:` appears {} times", values.len())),
    }
}

const WORKED_CASE_KEYS: [&str; 9] = [
    "rule", "file", "expect", "says", "unmapped", "strict", "output", "error", "status",
];

fn parse_worked_case(expect: &str, english: String) -> Result<WorkedCase, String> {
    if let Some(line) = expect.lines().find(|line| {
        let key = line.split_once(':').map_or("", |(key, _)| key);
        !WORKED_CASE_KEYS.contains(&key)
    }) {
        return Err(format!(
            "`{line}`: the README runs `pappaya run grades.papx` with no arguments, no input and one file, so the case may use only {WORKED_CASE_KEYS:?}"
        ));
    }
    let rule = single_value(expect, "rule")?;
    if rule.as_deref() != Some("E16") {
        return Err(format!("the worked case's rule is {rule:?}, not E16"));
    }
    let verdict = single_value(expect, "expect")?;
    if verdict.as_deref() != Some("accept") {
        return Err(format!("the worked case expects {verdict:?}, not accept"));
    }
    let file = single_value(expect, "file")?.ok_or("the worked case names no file")?;
    let input = unescape(
        file.strip_prefix("scores.txt ")
            .ok_or("the worked case's file is not scores.txt")?,
    )?;
    let status = match single_value(expect, "status")? {
        None => 0,
        Some(status) => status.parse().map_err(|_| format!("status {status:?}"))?,
    };
    Ok(WorkedCase {
        english,
        strict: as_lines(field_values(expect, "strict")),
        input,
        output: as_lines(field_values(expect, "output")),
        error: as_lines(field_values(expect, "error")),
        status,
    })
}

fn worked_case() -> WorkedCase {
    parse_worked_case(
        &read(&format!("{WORKED_CASE}.expect")),
        read(&format!("{WORKED_CASE}.pap")),
    )
    .unwrap_or_else(|problem| panic!("{WORKED_CASE}.expect: {problem}"))
}

#[test]
fn the_worked_case_must_be_one_accepted_e16_case() {
    let expect = read(&format!("{WORKED_CASE}.expect"));
    assert!(parse_worked_case(&expect, String::new()).is_ok());
    let mutants = [
        expect.replacen("expect: accept", "expect: refuse", 1),
        expect.replacen("rule: E16", "rule: E15", 1),
        expect.replacen("rule: E16\n", "rule: E16\nrule: E16\n", 1),
        expect.replacen("expect: accept\n", "expect: accept\nexpect: accept\n", 1),
        expect.replacen("file: ", "file: scores.txt x\nfile: ", 1),
        format!("{expect}status: 0\nstatus: 0\n"),
        expect.replacen("rule: E16\n", "", 1),
        format!("{expect}argument: extra\n"),
        format!("{expect}input: Ann 72\n"),
        format!("{expect}says-file: other.pap\n"),
        format!("{expect}output\n"),
    ];
    for mutant in mutants {
        assert_ne!(mutant, expect);
        assert!(
            parse_worked_case(&mutant, String::new()).is_err(),
            "{mutant}"
        );
    }
}

const ENGLISH_SPEC: &str = "spec/english-v0.md";

fn spec_worked_program(spec: &str) -> Option<String> {
    let (_, after) = spec.split_once("\n**E16**")?;
    let (_, block) = after.split_once("\n```\n")?;
    let (program, _) = block.split_once("\n```\n")?;
    Some(format!("{program}\n"))
}

fn worked_program_problems(spec: &str, english: &str, expect: &str) -> Vec<String> {
    let mut problems = Vec::new();
    match spec_worked_program(spec) {
        None => problems.push(format!("{ENGLISH_SPEC} shows no E16 program")),
        Some(shown) if shown != english => problems.push(format!(
            "the E16 program in {ENGLISH_SPEC} is not {WORKED_CASE}.pap:\n{shown}"
        )),
        Some(_) => {}
    }
    let lines: Vec<&str> = english.lines().filter(|line| !line.is_empty()).collect();
    let says = field_values(expect, "says");
    if says != lines {
        problems.push(format!(
            "the `says:` lines of {WORKED_CASE}.expect are not the lines of {WORKED_CASE}.pap"
        ));
    }
    problems
}

#[test]
fn the_worked_program_is_the_same_in_the_spec_the_case_and_its_say_back() {
    let spec = read(ENGLISH_SPEC);
    let english = read(&format!("{WORKED_CASE}.pap"));
    let expect = read(&format!("{WORKED_CASE}.expect"));
    let problems = worked_program_problems(&spec, &english, &expect);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let threshold = "at least 70 (70 is included)";
    let raised = "at least 71 (71 is included)";
    for (spec, english, expect) in [
        (
            replaced_once(&spec, threshold, raised),
            english.clone(),
            expect.clone(),
        ),
        (
            spec.clone(),
            english.replacen(threshold, raised, 1),
            expect.clone(),
        ),
        (
            spec.clone(),
            english.clone(),
            expect.replacen(threshold, raised, 1),
        ),
        (
            spec.clone(),
            english.replacen("\n\n", "\n", 1),
            expect.clone(),
        ),
        (
            spec.replacen("\n**E16**", "\n**E17**", 1),
            english.clone(),
            expect.clone(),
        ),
    ] {
        assert!(!worked_program_problems(&spec, &english, &expect).is_empty());
    }
}

fn streams(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let output = command::pappaya()
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("pappaya runs");
    (
        output.status.code().expect("pappaya exits with a status"),
        String::from_utf8(output.stdout).expect("standard output is UTF-8"),
        String::from_utf8(output.stderr).expect("standard error is UTF-8"),
    )
}

fn terminal(dir: &Path, program: &Path, args: &[&str]) -> (i32, String) {
    let log_dir = Scratch::new();
    let log = log_dir.dir().join("terminal.log");
    let file = File::create(&log).expect("terminal log");
    let status = command::colourless(Command::new(program))
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::null())
        .stdout(file.try_clone().expect("a second handle on the log"))
        .stderr(file)
        .status()
        .expect("the program runs");
    let code = status.code().expect("the program exits with a status");
    (code, fs::read_to_string(&log).expect("terminal log text"))
}

fn pappaya(dir: &Path, args: &[&str]) -> (i32, String) {
    terminal(dir, Path::new(env!("CARGO_BIN_EXE_pappaya")), args)
}

fn checked_and_run(dir: &Path, file: &str, case: &WorkedCase) -> (String, String) {
    let (checked, check_output) = pappaya(dir, &["check", file]);
    assert_eq!((checked, check_output.as_str()), (0, ""), "{file}");
    assert_eq!(
        streams(dir, &["run", file]),
        (case.status, case.output.clone(), case.error.clone()),
        "{file}"
    );
    let (ran, run_output) = pappaya(dir, &["run", file]);
    assert_eq!(ran, case.status, "{file}");
    assert_eq!(
        run_output,
        format!("{}{}", case.output, case.error),
        "{file}"
    );
    (check_output, run_output)
}

const DEMO_SECTION: &str = "One-minute demo";
const DRAFT: &str = r#"For each score from 49 to 51:
1. If the score is more than 50, say "pass".
1. Otherwise, say "fail".
"#;
const EXPECTED_SCORES: &str = "49 → fail, 50 → pass, 51 → pass";

fn corrected() -> String {
    DRAFT.replace("more than", "at least")
}

fn demo_commands(work: &Scratch, file: &str, source: &str, expected: &str) -> String {
    work.file(file, source);
    let mut log = String::new();
    for command in ["check", "explain", "run"] {
        let (code, stdout, stderr) = streams(work.dir(), &[command, file]);
        assert_eq!((code, stderr.as_str()), (0, ""), "{command} {file}");
        match command {
            "check" => assert!(stdout.is_empty()),
            "run" => assert_eq!(stdout, expected),
            _ => {}
        }
        log.push_str(&format!("$ pappaya {command} {file}\n{stdout}"));
    }
    assert_eq!(fs::read_dir(work.dir()).unwrap().count(), 1);
    assert_eq!(fs::read_to_string(work.dir().join(file)).unwrap(), source);
    log
}

#[test]
fn the_one_minute_demo_exposes_the_wrong_boundary_and_matches_the_binary() {
    let readme = read("README.md");
    let document = parse(&readme);
    let demo: Vec<&Block> = document
        .blocks
        .iter()
        .filter(|code| code.section == DEMO_SECTION)
        .map(|code| &code.block)
        .collect();
    assert_eq!(
        demo.first().copied(),
        document.blocks.first().map(|b| &b.block)
    );
    assert_eq!(demo.len(), 3);
    assert!(readme.contains("Change `more than` to `at least`"));
    assert!(
        readme
            .split_once("```")
            .unwrap()
            .0
            .contains(EXPECTED_SCORES)
    );
    let first = demo_commands(&Scratch::new(), "draft.pap", DRAFT, "fail\nfail\npass\n");
    let work = Scratch::new();
    let expected = "fail\npass\npass\n";
    let mut second = demo_commands(&work, "pass.pap", &corrected(), expected);
    assert_eq!(
        streams(work.dir(), &["build", "pass.pap", "-o", "verdict"]),
        (0, String::new(), String::new())
    );
    assert_eq!(fs::read_dir(work.dir()).unwrap().count(), 2);
    assert_eq!(
        fs::read_to_string(work.dir().join("pass.pap")).unwrap(),
        corrected()
    );
    let executable = work.dir().join("verdict");
    let bytes = fs::read(&executable).unwrap();
    let result = Command::new(&executable)
        .current_dir(work.dir())
        .stdin(Stdio::null())
        .output()
        .expect("the native demo runs");
    assert_eq!(result.status.code(), Some(0));
    assert!(result.stderr.is_empty());
    assert_eq!(result.stdout, expected.as_bytes());
    assert_eq!(fs::read_dir(work.dir()).unwrap().count(), 2);
    assert_eq!(
        fs::read_to_string(work.dir().join("pass.pap")).unwrap(),
        corrected()
    );
    assert_eq!(fs::read(executable).unwrap(), bytes);
    second.push_str(&format!(
        "$ pappaya build pass.pap -o verdict\n$ ./verdict\n{expected}"
    ));
    assert_eq!(demo[0], &block("text", DRAFT.to_owned()));
    assert_eq!(demo[1], &block("console", first));
    assert_eq!(demo[2], &block("console", second));
}

fn tour_blocks() -> Vec<Block> {
    let case = worked_case();
    let work = Scratch::new();
    work.file("grades.pap", &case.english);
    work.file("grades.papx", &case.strict);
    work.file("scores.txt", &case.input);
    let (check_output, run_output) = checked_and_run(work.dir(), "grades.pap", &case);
    assert_eq!(
        checked_and_run(work.dir(), "grades.papx", &case),
        (check_output.clone(), run_output.clone())
    );
    let (refused, refusal) = pappaya(&repo().join(REFUSED_FOLDER), &["check", REFUSED_FILE]);
    assert_eq!(refused, 3);
    vec![
        block("text", case.english),
        block("text", case.input),
        block(
            "console",
            format!(
                "$ pappaya check grades.pap\n{check_output}$ pappaya run grades.pap\n{run_output}"
            ),
        ),
        block("text", case.strict),
        block("text", read(&format!("{REFUSED_FOLDER}/{REFUSED_FILE}"))),
        block(
            "console",
            format!("$ pappaya check {REFUSED_FILE}\n{refusal}$ echo $?\n{refused}\n"),
        ),
    ]
}

const TOUR_SECTION: &str = "A first look";

fn block_problems(readme: &str, tour: &[Block]) -> Vec<String> {
    let document = parse(readme);
    if document.blocks.iter().any(|code| !code.closed) {
        return vec!["a fenced block is never closed".to_owned()];
    }
    if readme.to_lowercase().contains("<code") {
        return vec!["raw HTML <code> is not checked; use a code span".to_owned()];
    }
    let (shown, rest): (Vec<&CodeBlock>, Vec<&CodeBlock>) = document
        .blocks
        .iter()
        .partition(|code| code.section == TOUR_SECTION);
    let mut problems: Vec<String> = rest
        .iter()
        .filter(|code| code.section != DEMO_SECTION && code.block.lang != "bash")
        .map(|code| {
            format!(
                "a code block marked {:?} outside {TOUR_SECTION} is not bash:\n{}",
                code.block.lang, code.block.text
            )
        })
        .collect();
    if shown.len() != tour.len() {
        problems.push(format!(
            "{TOUR_SECTION} has {} code blocks; the tour has {}",
            shown.len(),
            tour.len()
        ));
        return problems;
    }
    problems.extend(
        shown
            .iter()
            .zip(tour)
            .enumerate()
            .filter(|(_, (shown, wanted))| shown.block != **wanted)
            .map(|(n, (shown, wanted))| {
                format!(
                    "block {} shows\n{:?}\ninstead of\n{wanted:?}",
                    n + 1,
                    shown.block
                )
            }),
    );
    problems
}

fn help_commands() -> Vec<String> {
    let (status, text) = pappaya(&repo(), &["--help"]);
    assert_eq!(status, 0);
    text.lines()
        .skip_while(|line| line.trim() != "Commands:")
        .skip(1)
        .take_while(|line| !line.trim().is_empty())
        .filter_map(|line| line.split_whitespace().next().map(str::to_owned))
        .collect()
}

fn names_a_code(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| {
            let mut chars = word.chars();
            word.len() == 5
                && chars.next().is_some_and(|c| c.is_ascii_uppercase())
                && chars.all(|c| c.is_ascii_digit())
        })
}

fn table_commands(readme: &str) -> Vec<String> {
    readme
        .lines()
        .filter_map(|line| line.strip_prefix("| `"))
        .filter_map(|rest| rest.split('`').next())
        .filter(|cell| cell.starts_with("pappaya "))
        .map(str::to_owned)
        .collect()
}

enum Shown {
    Shell(String),
    Span(String),
    Output(String),
}

impl Shown {
    fn text(&self) -> &str {
        match self {
            Shown::Shell(text) | Shown::Span(text) | Shown::Output(text) => text,
        }
    }
}

fn command_lines(document: &Document) -> Vec<Shown> {
    let mut shown = Vec::new();
    for code in &document.blocks {
        let lines = code.block.text.lines().map(str::to_owned);
        match code.block.lang.as_str() {
            "bash" | "command" => shown.extend(lines.map(Shown::Shell)),
            "console" => shown.extend(lines.map(|line| match line.strip_prefix("$ ") {
                Some(command) => Shown::Shell(command.to_owned()),
                None => Shown::Output(line),
            })),
            _ => shown.extend(lines.map(Shown::Output)),
        }
    }
    shown.extend(document.code.iter().cloned().map(Shown::Span));
    shown
}

const SHOWN_LANGS: [&str; 3] = ["bash", "console", "text"];

fn block_kind_problems(document: &Document) -> Vec<String> {
    let mut problems = Vec::new();
    if document.blocks.iter().any(|code| !code.closed) {
        problems.push("a fenced block is never closed".to_owned());
    }
    problems.extend(
        document
            .blocks
            .iter()
            .filter(|code| !SHOWN_LANGS.contains(&code.block.lang.as_str()))
            .map(|code| {
                format!(
                    "a block marked {:?} is neither run nor compared; mark it bash, console or text:\n{}",
                    code.block.lang, code.block.text
                )
            }),
    );
    problems
}

fn character_reference_problems(markdown: &str, document: &Document) -> Vec<String> {
    document
        .text
        .iter()
        .filter(|(range, _)| markdown[range.clone()].contains("&#"))
        .map(|(range, decoded)| {
            format!(
                "write {decoded:?} as itself, not as the numeric character reference {:?}",
                &markdown[range.clone()]
            )
        })
        .collect()
}

const CLONE_URL: &str = "https://github.com/Unified-Open-Intelligence/pappaya-lang.git";
const CARGO_RUN: [&str; 5] = ["cargo", "run", "-p", "pappaya-cli", "--"];
const SHELL_SYNTAX: [char; 9] = ['(', ')', '$', '`', '{', '}', ';', '|', '&'];
const REFUSED_EXITS: [i32; 4] = [64, 66, 70, 74];
const CARGO_CHECKS: [&str; 5] = [
    "cargo test --workspace",
    "cargo clippy --workspace --all-targets -- -D warnings",
    "cargo fmt --all --check",
    "cargo clippy --workspace --all-targets --locked -- -D warnings",
    "cargo test --workspace --locked --release --no-fail-fast",
];
const CARGO_INSTALL: [&str; 5] = [
    "cargo",
    "install",
    "--locked",
    "--path",
    "crates/pappaya-cli",
];
const PLAIN_FORMS: &str = "`pappaya <arguments>`, `cargo run -p pappaya-cli -- <arguments>`, `cd pappaya`, the clone or the install";

fn mentions_pappaya(text: &str) -> bool {
    text.to_lowercase().contains("pappaya")
}

fn is_program_word(word: &str) -> bool {
    let lowered = word.to_lowercase();
    let name = lowered.rsplit(['/', '\\']).next().unwrap_or_default();
    name == "pappaya" || name.starts_with("pappaya.")
}

fn is_cargo_word(word: &str) -> bool {
    let unquoted = word.trim_start_matches('\\').trim_matches(['"', '\'']);
    let lowered = unquoted.to_lowercase();
    let name = lowered.rsplit(['/', '\\']).next().unwrap_or_default();
    name == "cargo" || name == "cargo.exe"
}

enum Form {
    Run(Vec<String>),
    Setup,
}

fn plain_form(words: &[&str]) -> Option<Form> {
    let owned = |rest: &[&str]| rest.iter().map(|word| (*word).to_owned()).collect();
    match words {
        ["pappaya", rest @ ..] => Some(Form::Run(owned(rest))),
        _ if words.starts_with(&CARGO_RUN) => Some(Form::Run(owned(&words[CARGO_RUN.len()..]))),
        ["cd", "pappaya"] => Some(Form::Setup),
        ["git", "clone", url, "pappaya"] if *url == CLONE_URL => Some(Form::Setup),
        _ if words == CARGO_INSTALL => Some(Form::Setup),
        _ => None,
    }
}

fn refused_tools(words: &[&str]) -> Vec<&'static str> {
    let mut refused = Vec::new();
    if words.contains(&"alias") {
        refused.push("`alias` hides the program the test runs");
    }
    if words
        .windows(2)
        .any(|pair| pair[0] == "cargo" && (pair[1] == "r" || pair[1].starts_with('+')))
    {
        refused.push("write `cargo run`, with no shorthand or toolchain");
    }
    refused
}

fn is_documented_cargo(words: &[&str]) -> bool {
    words.starts_with(&CARGO_RUN)
        || words == CARGO_INSTALL
        || CARGO_CHECKS
            .iter()
            .any(|check| check.split_whitespace().eq(words.iter().copied()))
}

fn line_problems(line: &str) -> Vec<String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let mut problems: Vec<String> = refused_tools(&words)
        .into_iter()
        .map(|why| format!("{why}: {line}"))
        .collect();
    if line.trim_end().ends_with('\\') {
        problems.push(format!(
            "a shown command may not continue onto the next line: {line}"
        ));
    }
    if words.iter().any(|word| is_cargo_word(word)) && !is_documented_cargo(&words) {
        problems.push(format!(
            "a shown cargo command must be `cargo run -p pappaya-cli -- <arguments>`, the install or one of {CARGO_CHECKS:?}: {line}"
        ));
    }
    if !mentions_pappaya(line) {
        return problems;
    }
    if line.contains(['"', '\'']) {
        problems.push(format!("write the argument without quotes: {line}"));
    }
    if line.contains(SHELL_SYNTAX) {
        problems.push(format!("shell syntax the test does not run: {line}"));
    }
    if line.contains(['<', '>']) {
        problems.push(format!("a shown command may not redirect: {line}"));
    }
    if !problems.is_empty() {
        return problems;
    }
    match plain_form(&words) {
        Some(Form::Run(arguments)) if arguments.is_empty() => vec![format!(
            "a shown command runs `pappaya` with arguments; alone it only prints usage: {line}"
        )],
        Some(Form::Run(arguments)) => invocation_problems(&arguments, line),
        Some(Form::Setup) => Vec::new(),
        None => vec![format!(
            "a shown line that mentions pappaya must be {PLAIN_FORMS}: {line}"
        )],
    }
}

fn output_problems(line: &str) -> Vec<String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let prompt = words
        .first()
        .is_some_and(|word| !word.chars().any(char::is_alphanumeric));
    let command = line.starts_with('$') || prompt || words.iter().any(|word| is_program_word(word));
    if words.iter().any(|word| is_cargo_word(word)) {
        vec![format!(
            "a cargo command is shown as a `bash` line or a console `$ ` line, never as output: {line}"
        )]
    } else if mentions_pappaya(line) && command {
        vec![format!(
            "a command in a console block starts with `$ `: {line}"
        )]
    } else {
        Vec::new()
    }
}

fn shown_problems(shown: &Shown) -> Vec<String> {
    match shown {
        Shown::Output(line) => output_problems(line),
        Shown::Span(token) if !token.contains(char::is_whitespace) => {
            if is_program_word(token) && token != "pappaya" {
                vec![format!("write the program as `pappaya`: {token}")]
            } else {
                Vec::new()
            }
        }
        Shown::Shell(line) | Shown::Span(line) => line_problems(line),
    }
}

fn argument_problems(arguments: &[String], line: &str) -> Vec<String> {
    arguments
        .iter()
        .filter(|word| word.starts_with('/') || word.contains("..") || word.contains(['~', '$']))
        .map(|word| format!("`{word}` reaches outside the folder the command runs in: {line}"))
        .collect()
}

const PLACEHOLDERS: [(&str, &str); 2] = [("FILE", "grades.papx"), ("DIR", "conformance")];
const COMMAND_SECONDS: u64 = 120;
const CORE_SPEC: &str = "spec/pappaya-v0.md";

fn is_placeholder(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| c.is_ascii_uppercase())
}

fn copy_tree(from: &Path, to: &Path) {
    if from.is_dir() {
        fs::create_dir_all(to).expect("a folder for the copy");
        for entry in fs::read_dir(from).expect("a folder to copy") {
            let entry = entry.expect("a folder entry");
            copy_tree(&entry.path(), &to.join(entry.file_name()));
        }
    } else {
        fs::copy(from, to).expect("a file copy");
    }
}

fn names_a_repository_path(word: &str) -> bool {
    let repo_path = Path::new(word);
    !word.is_empty()
        && repo_path
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)))
        && repo().join(repo_path).exists()
}

#[derive(Clone)]
enum Outcome {
    Exited(i32, String, String),
    Unfinished,
}

fn run_shown(arguments: &[String]) -> Outcome {
    let case = worked_case();
    let work = Scratch::new();
    work.file("draft.pap", DRAFT);
    work.file("pass.pap", &corrected());
    let hello = "Say \"Hello.\".\n";
    work.file("example.pap", hello);
    work.file("said.pap", hello);
    work.file("shop/main.pap", hello);
    work.file(
        "example.papx",
        "function main(out: Stdout) {\n    print(out, \"Hello.\");\n}\n",
    );
    work.file("grades.pap", &case.english);
    work.file("grades.papx", &case.strict);
    work.file("scores.txt", &case.input);
    work.file(
        REFUSED_FILE,
        &read(&format!("{REFUSED_FOLDER}/{REFUSED_FILE}")),
    );
    let defaults = [CORE_SPEC.to_owned()];
    for word in arguments
        .iter()
        .chain(&defaults)
        .filter(|word| names_a_repository_path(word))
    {
        let copy = work.dir().join(word);
        if !copy.exists() {
            if let Some(parent) = copy.parent() {
                fs::create_dir_all(parent).expect("a parent folder for the copy");
            }
            copy_tree(&repo().join(word), &copy);
        }
    }
    let input = if arguments == ["fmt", "--stdin"] {
        let source = work.file(
            ".input",
            "function main(out: Stdout) { print(out, \"Hello.\"); }\n",
        );
        Stdio::from(File::open(source).expect("a program on standard input"))
    } else {
        Stdio::null()
    };
    let output = work.dir().join(".output");
    let error = work.dir().join(".error");
    let mut child = command::pappaya()
        .current_dir(work.dir())
        .args(arguments)
        .stdin(input)
        .stdout(File::create(&output).expect("a file for standard output"))
        .stderr(File::create(&error).expect("a file for standard error"))
        .spawn()
        .expect("pappaya starts");
    let started = std::time::Instant::now();
    loop {
        if let Some(status) = child.try_wait().expect("pappaya can be waited for") {
            let stdout = fs::read_to_string(&output).unwrap_or_default();
            let stderr = fs::read_to_string(&error).unwrap_or_default();
            return status.code().map_or(Outcome::Unfinished, |code| {
                Outcome::Exited(code, stdout, stderr)
            });
        }
        if started.elapsed().as_secs() >= COMMAND_SECONDS {
            let _ = child.kill();
            let _ = child.wait();
            return Outcome::Unfinished;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn shown_outcome(arguments: &[String]) -> Outcome {
    static RUNS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<Vec<String>, Outcome>>,
    > = std::sync::OnceLock::new();
    let runs = RUNS.get_or_init(Default::default);
    if let Some(outcome) = runs.lock().expect("the run cache").get(arguments) {
        return outcome.clone();
    }
    let outcome = run_shown(arguments);
    runs.lock()
        .expect("the run cache")
        .insert(arguments.to_vec(), outcome.clone());
    outcome
}

fn filled(shown: &[String]) -> Vec<String> {
    shown
        .iter()
        .map(|word| {
            PLACEHOLDERS
                .iter()
                .find(|(name, _)| name == word)
                .map_or_else(|| word.clone(), |(_, value)| (*value).to_owned())
        })
        .collect()
}

fn invocation_problems(shown: &[String], line: &str) -> Vec<String> {
    let mut problems: Vec<String> = shown
        .iter()
        .filter(|word| is_placeholder(word) && !PLACEHOLDERS.iter().any(|(name, _)| name == *word))
        .map(|word| format!("`{word}` is not a placeholder the test fills: {line}"))
        .collect();
    let arguments = filled(shown);
    problems.extend(argument_problems(&arguments, line));
    if !problems.is_empty() {
        return problems;
    }
    outcome_problems(&arguments, &shown_outcome(&arguments), line)
}

fn outcome_problems(arguments: &[String], outcome: &Outcome, line: &str) -> Vec<String> {
    let command = arguments.join(" ");
    match outcome {
        Outcome::Exited(code, _, stderr) if REFUSED_EXITS.contains(code) => vec![format!(
            "`pappaya {command}` ends with exit status {code}: {line}\n{stderr}"
        )],
        Outcome::Exited(code, _, stderr) if *code == 101 || stderr.contains("panicked") => {
            vec![format!("`pappaya {command}` panicked: {line}\n{stderr}")]
        }
        Outcome::Unfinished => vec![format!(
            "`pappaya {command}` did not exit within {COMMAND_SECONDS} seconds: {line}"
        )],
        Outcome::Exited(..) => Vec::new(),
    }
}

const GRADES_OUTPUT: &str = "Ann: merit\nDi: pass\nBo: fail\n";

const CLAIMS: &str = "crates/pappaya-cli/tests/front-door-claims.toml";
const PREVIEW: &str =
    "Pappaya 0.0.1 is a preview: its syntax, diagnostic codes and say-back may change before 0.1.";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Claims {
    editions_mechanism: bool,
    required: Vec<String>,
    refuted: Vec<String>,
    commands: Vec<Listed>,
}

fn claims() -> Claims {
    toml::from_str(&read(CLAIMS)).expect("a typed front-door inventory")
}

fn missing_preview(claims: &Claims, readme: &str) -> bool {
    !claims.editions_mechanism && claims.required.iter().any(|line| !readme.contains(line))
}

#[test]
fn the_front_pages_keep_the_preview_warning_and_drop_refuted_claims() {
    let mut claims = claims();
    let readme = read("README.md");
    assert_eq!(claims.required, [PREVIEW]);
    assert!(
        !missing_preview(&claims, &readme),
        "README.md must say {PREVIEW}"
    );
    claims.editions_mechanism = false;
    assert!(missing_preview(&claims, &readme.replace(PREVIEW, "")));
    claims.editions_mechanism = true;
    assert!(!missing_preview(&claims, ""));
    for path in tracked_paths().into_iter().filter(|path| public_page(path)) {
        let page = read(&path);
        for claim in &claims.refuted {
            assert!(!refuted(&page, claim), "{path} still says {claim}");
        }
    }
}

#[test]
fn each_old_claim_is_caught_on_current_pages_only() {
    let samples = [
        "Today only strict Pappaya is built.",
        "For now, nothing reads that English yet.",
        "It does not compile a program yet.",
        "The English that compiles is not built yet either.",
        "Building exact English into a native program is in progress.",
    ];
    let claims = claims();
    assert!(claims.refuted.iter().map(String::as_str).eq(OBSOLETE));
    assert_eq!(claims.refuted.len(), samples.len());
    for sample in samples {
        assert!(
            claims.refuted.iter().any(|claim| refuted(sample, claim)),
            "{sample}"
        );
    }
    for page in [
        "README.md",
        "CREDITS.md",
        ".github/README.md",
        "docs/guide/README.md",
        "docs/agents/README.md",
    ] {
        assert!(public_page(page), "{page}");
    }
    for page in ["other/page.md", "crates/test.rs", "docs/guidebook/page.md"] {
        assert!(!public_page(page), "{page}");
    }
}

#[test]
fn the_front_door_describes_checks_and_the_native_trust_boundary() {
    for path in [CORE_SPEC, ENGLISH_SPEC] {
        let spec = read(path);
        assert!(
            spec.contains("the checker checks it") && !spec.contains("the checker proves it"),
            "{path}"
        );
    }
    let security = read("SECURITY.md");
    for scope in [
        "`pappaya build`",
        "native binary",
        "system C library",
        "PAPPAYA_CACHE_DIR",
        "sandbox",
    ] {
        assert!(security.contains(scope), "SECURITY.md must cover {scope}");
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Listed {
    arguments: Vec<String>,
    status: i32,
    stdout: ExpectedOutput,
}

#[derive(Debug, serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum ExpectedOutput {
    Text(String),
    Digest { sha256: String },
}

impl ExpectedOutput {
    fn matches(&self, actual: &str) -> bool {
        match self {
            Self::Text(text) => text == actual,
            Self::Digest { sha256 } => {
                let work = Scratch::new();
                digest::sha256(&work.file("stdout", actual)) == *sha256
            }
        }
    }
}

fn conformance_cases(folder: &Path) -> usize {
    fs::read_dir(folder)
        .expect("a conformance folder")
        .map(|entry| entry.expect("a folder entry").path())
        .map(|path| {
            if path.is_dir() {
                conformance_cases(&path)
            } else {
                usize::from(path.extension().is_some_and(|ext| ext == "expect"))
            }
        })
        .sum()
}

fn listed_results() -> Vec<Listed> {
    let mut listed = claims().commands;
    let cases = conformance_cases(&repo().join("conformance")).to_string();
    for entry in &mut listed {
        if let ExpectedOutput::Text(text) = &mut entry.stdout {
            *text = text.replace("{case_count}", &cases);
        }
        if entry.arguments == ["explain", "grades.papx"] {
            let fixture = read(&format!("{WORKED_CASE}.expect"));
            assert!(
                entry
                    .stdout
                    .matches(&as_lines(field_values(&fixture, "unmapped")))
            );
        }
    }
    listed
}

fn shown_invocations(markdown: &str) -> Vec<(Vec<String>, String)> {
    command_lines(&parse(markdown))
        .into_iter()
        .filter_map(|shown| match shown {
            Shown::Shell(line) => Some(line),
            Shown::Span(line) if line.contains(char::is_whitespace) => Some(line),
            _ => None,
        })
        .filter_map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            match plain_form(&words) {
                Some(Form::Run(arguments)) if !arguments.is_empty() => {
                    Some((filled(&arguments), line))
                }
                _ => None,
            }
        })
        .collect()
}

fn listed_problems(markdown: &str, listed: &[Listed]) -> Vec<String> {
    let mut problems = Vec::new();
    for (arguments, line) in shown_invocations(markdown) {
        let command = arguments.join(" ");
        let Some(wanted) = listed.iter().find(|entry| entry.arguments == arguments) else {
            problems.push(format!(
                "`pappaya {command}` is shown, but the test lists no exit status and output for it: {line}"
            ));
            continue;
        };
        match shown_outcome(&arguments) {
            Outcome::Exited(code, stdout, stderr)
                if code != wanted.status || !wanted.stdout.matches(&stdout) =>
            {
                problems.push(format!(
                    "`pappaya {command}` ends with exit status {code} and prints\n{stdout}\ninstead of exit status {} and\n{:?}\n{stderr}",
                    wanted.status, wanted.stdout
                ));
            }
            Outcome::Exited(..) => {}
            Outcome::Unfinished => problems.push(format!(
                "`pappaya {command}` did not exit within {COMMAND_SECONDS} seconds: {line}"
            )),
        }
    }
    problems
}

const CODE_TAGS: [&str; 5] = ["<code", "<pre", "<samp", "<kbd", "<tt"];

fn code_tag_problems(markdown: &str, document: &Document) -> Vec<String> {
    document
        .html
        .iter()
        .map(|range| &markdown[range.clone()])
        .filter(|html| {
            let lowered = html.to_lowercase();
            CODE_TAGS.iter().any(|tag| lowered.contains(tag))
        })
        .map(|html| format!("raw HTML code is not checked; use a code span or block: {html}"))
        .collect()
}

fn command_problems(markdown: &str) -> Vec<String> {
    let document = parse(markdown);
    let mut problems = block_kind_problems(&document);
    problems.extend(code_tag_problems(markdown, &document));
    problems.extend(character_reference_problems(markdown, &document));
    for shown in command_lines(&document) {
        problems.extend(shown_problems(&shown));
        let line = shown.text();
        let words: Vec<&str> = line.split_whitespace().collect();
        for pair in words.windows(2).filter(|pair| pair[0] == "--path") {
            if !repo().join(pair[1]).join("Cargo.toml").is_file() {
                problems.push(format!("`--path {}` is not a crate: {line}", pair[1]));
            }
        }
    }
    problems
}

fn replaced_once(text: &str, from: &str, to: &str) -> String {
    assert_eq!(
        text.matches(from).count(),
        1,
        "{from:?} is in README.md once"
    );
    text.replacen(from, to, 1)
}

fn fenced(block: &Block) -> String {
    format!("```{}\n{}```\n", block.lang, block.text)
}

#[test]
fn the_readme_tour_is_copied_from_its_cases_and_their_real_output() {
    let readme = read("README.md");
    let problems = block_problems(&readme, &tour_blocks());
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_command_in_the_readme_and_contributing_is_one_pappaya_has() {
    let mut problems = command_problems(&read("README.md"));
    problems.extend(command_problems(&read("CONTRIBUTING.md")));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn listed_with(arguments: &[&str], status: i32, stdout: &str) -> Vec<Listed> {
    listed_results()
        .into_iter()
        .map(|entry| {
            if entry.arguments == arguments {
                Listed {
                    status,
                    stdout: ExpectedOutput::Text(stdout.to_owned()),
                    ..entry
                }
            } else {
                entry
            }
        })
        .collect()
}

fn build_guide_commands(guide: &str) -> String {
    replaced_once(
        guide,
        "\n| Source map line |\n|---|\n| `pappaya source map 1` |\n",
        "\n| Source map line |\n|---|\n| Version header |\n",
    )
}

#[test]
fn only_the_source_map_table_header_is_data() {
    let guide = "\n| Source map line |\n|---|\n| `pappaya source map 1` |\n";
    assert!(shown_invocations(&build_guide_commands(guide)).is_empty());
    for extra in [
        "\nRun `pappaya source map 1`.\n",
        "\n```bash\npappaya source map 1\n```\n",
        "| `pappaya source map 2` |\n",
        "\nRun `pappaya unknown`.\n",
        "\nRun `pappaya fmt --unknown`.\n",
    ] {
        let page = build_guide_commands(&format!("{guide}{extra}"));
        assert_eq!(
            listed_problems(&page, &listed_results()).len(),
            1,
            "{extra}"
        );
    }
}

#[test]
fn formatter_output_checks_every_byte() {
    let page = "Run `pappaya fmt --check examples`.";
    let mut wrong = listed_results();
    let entry = wrong
        .iter_mut()
        .find(|entry| entry.arguments == ["fmt", "--check", "examples"])
        .expect("the examples diff");
    let ExpectedOutput::Digest { sha256 } = &mut entry.stdout else {
        panic!("the examples diff needs its digest")
    };
    sha256.replace_range(0..1, if sha256.starts_with('0') { "1" } else { "0" });
    assert_eq!(listed_problems(page, &wrong).len(), 1);
}

#[test]
fn every_front_page_command_ends_as_the_inventory_lists() {
    let listed = listed_results();
    let pages = [
        read("README.md"),
        read("CONTRIBUTING.md"),
        read("docs/guide/README.md"),
        build_guide_commands(&read("docs/guide/13-building-and-running.md")),
        read("docs/guide/coming-later.md"),
    ];
    let mut unique = std::collections::HashSet::new();
    for entry in &listed {
        assert!(
            unique.insert(&entry.arguments),
            "duplicate entry {:?}",
            entry.arguments
        );
    }
    let mut problems: Vec<String> = pages
        .iter()
        .flat_map(|page| listed_problems(page, &listed))
        .collect();
    let shown: Vec<Vec<String>> = pages
        .iter()
        .flat_map(|page| shown_invocations(page))
        .map(|(arguments, _)| arguments)
        .collect();
    problems.extend(
        listed
            .iter()
            .filter(|entry| !shown.contains(&entry.arguments))
            .map(|entry| {
                format!(
                    "the test lists `pappaya {}`, which no front page shows",
                    entry.arguments.join(" ")
                )
            }),
    );
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_listed_results_catch_a_wrong_command_or_result() {
    let readme = read("README.md");
    let listed = listed_results();
    let refused_build = replaced_once(
        &readme,
        "`pappaya build grades.papx`",
        "`pappaya build missing-option.papx`",
    );
    assert!(command_problems(&refused_build).is_empty());
    assert!(
        !listed_problems(&refused_build, &listed).is_empty(),
        "a build the checker refuses passes"
    );
    let unlisted = format!("{readme}\nRun `pappaya check --json grades.papx`.\n");
    assert!(
        !listed_problems(&unlisted, &listed).is_empty(),
        "an unlisted command passes"
    );
    let wrong_output = GRADES_OUTPUT.replace("Ann: merit", "Ann: pass");
    for (arguments, status, stdout) in [
        (&["run", "grades.pap"][..], 0, wrong_output.as_str()),
        (&["check", REFUSED_FILE], 0, ""),
        (&["check", "grades.pap"], 3, ""),
        (&["build", "grades.papx"], 0, "built\n"),
        (&["--help"], 0, ""),
    ] {
        assert!(
            !listed_problems(&readme, &listed_with(arguments, status, stdout)).is_empty(),
            "a wrong result for `pappaya {}` passes",
            arguments.join(" ")
        );
    }
    let arguments = ["run".to_owned(), "grades.papx".to_owned()];
    let line = "pappaya run grades.papx";
    for outcome in [
        Outcome::Exited(70, String::new(), String::new()),
        Outcome::Exited(101, String::new(), String::new()),
        Outcome::Exited(0, String::new(), "thread 'main' panicked".to_owned()),
        Outcome::Unfinished,
    ] {
        assert!(!outcome_problems(&arguments, &outcome, line).is_empty());
    }
    let clean = Outcome::Exited(0, GRADES_OUTPUT.to_owned(), String::new());
    assert!(outcome_problems(&arguments, &clean, line).is_empty());
}

#[test]
fn the_readme_checks_catch_each_kind_of_drift() {
    let readme = read("README.md");
    let tour = tour_blocks();
    let run = fenced(&tour[2]);
    let refusal = fenced(&tour[5]);
    let drifted =
        replaced_once(&readme, &run, &run.replace("Ann: merit", "Ann: pass")) + "\n" + &run;
    let swapped = replaced_once(&replaced_once(&readme, &run, "@RUN@"), &refusal, &run)
        .replace("@RUN@", &refusal);
    let wrong = "$ pappaya run grades.pap\nAnn: pass\n";
    let block_mutants = [
        ("a drifted block with a true copy later", drifted),
        ("swapped transcripts", swapped),
        ("a bare fence", format!("{readme}\n```\n{wrong}```\n")),
        ("an sh fence", format!("{readme}\n```sh\n{wrong}```\n")),
        (
            "a tilde console fence",
            format!("{readme}\n~~~console\n{wrong}~~~\n"),
        ),
        (
            "an indented block",
            format!("{readme}\n    $ pappaya run grades.pap\n    Ann: pass\n"),
        ),
    ];
    for (name, mutant) in block_mutants {
        assert!(!block_problems(&mutant, &tour).is_empty(), "{name} passes");
    }
    let command_mutants = [
        ("pappaya --help\n", "pappaya bulid grades.papx\n"),
        ("pappaya --help\n", "pappaya --helpme\n"),
        ("pappaya --help\n", "pappaya check --helpme grades.papx\n"),
        (
            "pappaya --help\n",
            "./target/release/pappaya chekc grades.papx\n",
        ),
        ("pappaya --help\n", "cd x && pappaya chekc grades.papx\n"),
        (
            "pappaya --help\n",
            "pappaya conformance conformance extra\n",
        ),
        (
            "pappaya --help\n",
            "pappaya check --json --json grades.papx\n",
        ),
        ("pappaya --help\n", "pappaya conformance --spec\n"),
        ("pappaya --help\n", "pappaya check\n"),
        ("pappaya --help\n", "$ pappaya bulid\n"),
        ("pappaya --help\n", "pappaya check --fix grades.papx\n"),
        ("| `pappaya run FILE` |", "| `pappaya test FILE` |"),
        (
            "| `pappaya check FILE` |",
            "| `pappaya check --strict FILE` |",
        ),
        (
            "Today the `pappaya` command checks",
            "Today `pappaya lint FILE` checks",
        ),
        (
            "cargo run -p pappaya-cli -- conformance conformance",
            "cargo run --bin pappaya -- build",
        ),
        ("--path crates/pappaya-cli", "--path crates/pappaya"),
    ];
    for (from, to) in command_mutants {
        let mutant = replaced_once(&readme, from, to);
        assert!(!command_problems(&mutant).is_empty(), "{to:?} passes");
    }
    assert!(command_problems("Run `pappaya run grades.papx --json`.").is_empty());
    let quoted = format!("{readme}\n> ```console\n> $ pappaya chekc grades.papx\n> ```\n");
    assert!(
        !command_problems(&quoted).is_empty(),
        "a quoted command passes"
    );
    assert!(
        !block_problems(&quoted, &tour).is_empty(),
        "a quoted block passes"
    );
    let extra = replaced_once(
        &readme,
        "\n## Installing from source",
        "\n```bash\npappaya conformance conformance extra\n```\n\n## Installing from source",
    );
    assert!(
        !block_problems(&extra, &tour).is_empty(),
        "an extra tour block passes"
    );
    assert!(
        !command_problems(&extra).is_empty(),
        "an extra argument passes"
    );
    let unclosed =
        format!("{readme}\n> ```bash\n> pappaya check grades.papx\n\nAfter the quote.\n");
    assert!(
        !block_problems(&unclosed, &tour).is_empty(),
        "an unclosed quoted fence passes"
    );
    let open_fence = format!("{readme}\n```bash\npappaya check grades.papx\n");
    assert!(
        !block_problems(&open_fence, &tour).is_empty(),
        "an unclosed fence passes"
    );
    for open in [
        "```bash\npappaya --help\n~~~\n",
        "````bash\npappaya --help\n```\n",
        "```bash\npappaya --help\n``` bash\n",
        "```bash\npappaya --help\n```bash\n",
        "```bash\necho fine\n    ```\n",
        "~~~bash\npappaya --help\n```\n",
        "> ```bash\n> pappaya --help\n```\n",
    ] {
        let mutant = format!("{readme}\n{open}");
        assert!(
            !block_problems(&mutant, &tour).is_empty(),
            "an unclosed fence passes: {open:?}"
        );
    }
    for closed in [
        "```bash\npappaya --help\n````\n",
        "```bash\npappaya --help\n```   \n",
        "- Run:\n  ```bash\n  pappaya --help\n  ```\n",
        "> ```bash\n> pappaya --help\n> ```\n",
        "```bash\n```\n",
    ] {
        assert!(
            parse(closed).blocks.iter().all(|code| code.closed),
            "a closed fence is called open: {closed:?}"
        );
    }
    let html = format!("{readme}\nRun <code>pappaya chekc grades.papx</code>.\n");
    assert!(
        !block_problems(&html, &tour).is_empty(),
        "raw HTML code passes"
    );
    assert_eq!(
        parse("```text\n> kept\n```\n").blocks[0].block.text,
        "> kept\n",
        "a quote marker inside a fence is stripped"
    );
    for drift in [
        "Run ``pappaya chekc grades.papx``.",
        "Run `pappaya\nchekc grades.papx`.",
        "Run ```pappaya chekc` grades.papx```.",
        "Run `RUST_LOG=1 pappaya chekc grades.papx`.",
        "Run `cargo run --package pappaya-cli -- chekc grades.papx`.",
        "Run `cargo run --bin=pappaya -- chekc grades.papx`.",
        "Run `pappaya check --json=yes grades.papx`.",
        "Run `pappaya conformance --spec --json conformance`.",
        "Run `pappaya help chekc`.",
        "Run `pappaya check --json=false grades.papx`.",
        "Run `pappaya conformance --spec --unknown conformance`.",
        "Run `pappaya check NAME`.",
        "```bash\npappaya \\\n  chekc grades.papx\n```\n",
        "```bash\nRUST_LOG=1 pappaya chekc grades.papx > out.txt\n```\n",
        "Run `pappaya run examples/no-such.papx`.",
        "Run `pappaya check missing.papx`.",
        "Run `pappaya check grades.papx > out.txt`.",
        "Run `pappaya check grades.papx 2>&1 | head`.",
        "```bash\npappaya check grades.papx > CONTRIBUTING.md\n```\n",
        "```bash\npappaya check grades.papx >> notes.txt\n```\n",
        "```bash\npappaya run grades.papx < scores.txt\n```\n",
        "```bash\npappaya check grades.papx 2> errors.txt\n```\n",
        "```bash\ntime pappaya check grades.papx\n```\n",
        "```bash\nenv pappaya check grades.papx\n```\n",
        "```bash\ntimeout 5 pappaya chekc grades.papx\n```\n",
        "```bash\n(pappaya check grades.papx)\n```\n",
        "```bash\nif pappaya check grades.papx; then echo ok; fi\n```\n",
        "```bash\necho $(pappaya check grades.papx)\n```\n",
        "```bash\necho `pappaya check grades.papx`\n```\n",
        "```console\n$ time pappaya check grades.papx\n```\n",
        "Run `pappaya check \"grades.papx\"`.",
        "Run `pappaya check 'grades.papx'`.",
        "Run `pappaya conformance /`.",
        "- ```bash\n  pappaya frobnicate\n\n  text\n",
        "- ```bash\n  pappaya frobnicate\n  ```\n",
        "-     pappaya frobnicate\n",
        "> ```bash\n> pappaya frobnicate\n> ```\n",
        "```bash\ncargo run -- frobnicate\n```\n",
        "```bash\necho hi; cargo run -- frobnicate\n```\n",
        "```bash\ncargo build\n```\n",
        "Run `cargo run -- frobnicate`.",
        "\\` x `pappaya frobnicate`\n",
        "> Run `pappaya\nfrobnicate`.\n",
        "| a | b` |\n|---|---|\n| `pappaya frobnicate` | c |\n",
        "```console\n$ pappaya --help \\\n> frobnicate\n```\n",
        "&#96;pappaya frobnicate&#96;\n",
        "Run &#x60;pappaya frobnicate&#x60; now.\n",
        "```text\npappaya frobnicate\n```\n",
        "```text\n% pappaya frobnicate\n```\n",
        "```bash\npappaya \\\n  check grades.papx\n```\n",
        "Run `pappaya check grades.papx | head`.",
        "Run `RUST_LOG=1 pappaya check grades.papx`.",
        "```sh\npappaya chekc grades.papx\n```\n",
        "```Bash\npappaya chekc grades.papx\n```\n",
        "```shell\npappaya chekc grades.papx\n```\n",
        "```zsh\npappaya chekc grades.papx\n```\n",
        "```\npappaya chekc grades.papx\n```\n",
        "- Build it:\n\n    ```bash\n    pappaya chekc grades.papx\n    ```\n",
        "```console\n% pappaya chekc grades.papx\n```\n",
        "```console\n$pappaya chekc grades.papx\n```\n",
        "```console\nme@host:~ pappaya chekc grades.papx\n```\n",
        "```bash\npappaya check grades.papx\n",
        "Indented:\n\n    pappaya chekc grades.papx\n",
        "```bash\nalias p=pappaya\np chekc grades.papx\n```\n",
        "```bash\ncargo r -p pappaya-cli -- chekc grades.papx\n```\n",
        "```bash\ncargo install --path crates/pappaya-cli\n```\n",
        "```bash\ncargo +stable run -p pappaya-cli -- chekc grades.papx\n```\n",
        "```bash\ncargo run --manifest-path crates/pappaya-cli/Cargo.toml -- chekc grades.papx\n```\n",
        "```bash\ncargo run -p pappaya-cli --release -- check grades.papx\n```\n",
        "```bash\npappaya.exe chekc grades.papx\n```\n",
        "```bash\nPappaya check grades.papx\n```\n",
        "```bash\nRUST_LOG=1 pappaya check grades.papx\n```\n",
        "Run `pappaya.exe check grades.papx`.",
        "Run `PAPPAYA`.",
        "Run `cargo r -p pappaya-cli -- check grades.papx`.",
        "Run `pappaya check ../grades.papx`.",
        "Run `pappaya check ~/grades.papx`.",
        "Run `pappaya check $HOME/grades.papx`.",
        "Run `pappaya check conformance/../grades.papx`.",
        "```bash\npappaya\n```\n",
        "```console\n$ pappaya\n```\n",
        "```bash\n\\cargo run -- frobnicate\n```\n",
        "```bash\n\"cargo\" build\n```\n",
        "```bash\n/usr/bin/cargo build\n```\n",
        "```bash\ncargo.exe build\n```\n",
        "```console\n$ \\cargo build\n```\n",
        "```console\n% cargo build\n```\n",
        "```text\ncargo build\n```\n",
        "Run <code>pappaya chekc grades.papx</code>.\n",
        "<pre>pappaya chekc grades.papx</pre>\n",
    ] {
        assert!(!command_problems(drift).is_empty(), "{drift:?} passes");
    }
    for fine in [
        "Run `pappaya help check`.",
        "1.  item\n\n    more text\n",
        "```bash\ncargo test --workspace\ncargo fmt --all --check\n```\n",
        "Fish &amp; chips.\n",
        "- Build it:\n  ```bash\n  pappaya check grades.papx\n  ```\n",
        "> ```bash\n> pappaya check grades.papx\n> ```\n",
        "```bash\ncargo run -p pappaya-cli -- check grades.papx\n```\n",
        "```bash\ncargo install --locked --path crates/pappaya-cli\npappaya --help\n```\n",
        "```console\n$ pappaya check grades.papx\npappaya: cannot read x.papx\n```\n",
        "Use the `pappaya` command from `crates/pappaya-cli`.",
        "```bash\ngit clone https://github.com/Unified-Open-Intelligence/pappaya-lang.git pappaya\ncd pappaya\n```\n",
        "Run `pappaya check --json grades.papx`.",
        "Run `pappaya conformance --spec spec/pappaya-v0.md conformance`.",
        "Run `pappaya run grades.papx a -- b`.",
        "Run `pappaya check --help`.",
    ] {
        assert!(command_problems(fine).is_empty(), "{fine}");
    }
}

const ABORTS: [(&str, &str, &str); 5] = [
    ("Integer overflow", "r1-types/overflow", "R0001"),
    (
        "an index out of range",
        "r15-numbers-and-text/index-out-of-range",
        "R0002",
    ),
    (
        "division by zero",
        "r15-numbers-and-text/division-by-zero",
        "R0003",
    ),
    (
        "a call stack over its limit",
        "r17-entry/call-depth",
        "R0004",
    ),
    (
        "output that cannot be written",
        "r18-handles/closed-output",
        "R0005",
    ),
];

#[test]
fn each_run_time_abort_the_readme_names_is_a_conformance_case() {
    let readme = read("README.md");
    for (phrase, case, code) in ABORTS {
        assert!(readme.contains(phrase), "README.md does not name {phrase}");
        let expect = read(&format!("conformance/{case}.expect"));
        assert!(
            expect
                .lines()
                .any(|line| line == format!("expect: abort {code}")),
            "conformance/{case} does not abort with {code}"
        );
    }
}

#[test]
fn main_needs_no_parameter_for_its_result_and_takes_arguments_as_a_list() {
    let readme = read("README.md");
    assert!(readme.contains("Apart from `main`'s return value and exit status"));
    assert!(readme.contains("a `List[String]` that holds its command-line arguments"));
    let result_folder = repo().join("conformance/r19-exit");
    assert!(read("conformance/r19-exit/ok-value-is-written.papx").starts_with("function main() "));
    assert_eq!(
        pappaya(&result_folder, &["run", "ok-value-is-written.papx"]),
        (0, "[1, 2]\n".to_owned())
    );
    let arguments_folder = repo().join("conformance/r18-handles");
    assert!(read("conformance/r18-handles/arguments.papx").contains("args: List[String]"));
    assert_eq!(
        pappaya(
            &arguments_folder,
            &["run", "arguments.papx", "a.csv", "-v", "3"]
        ),
        (0, "a.csv,-v,3\n".to_owned())
    );
}

#[test]
fn a_command_line_pappaya_cannot_use_or_a_file_it_cannot_read_names_no_code() {
    let readme = read("README.md");
    assert!(readme.contains("A command line `pappaya` cannot use, such as one with no file name, an unknown option or an existing file that does not end in `.papx` or `.pap`, ends with exit status 64. A file that cannot be read, such as a missing file or one that is not UTF-8, ends with exit status 66, and the message names the file. Neither is a diagnostic, so neither names a code."));
    let work = Scratch::new();
    work.file("grades.ppx", "function main() {}\n");
    work.file("grades.papx", "function main() {}\n");
    fs::write(work.dir().join("bytes.papx"), [0xff, 0xfe]).expect("a file that is not UTF-8");
    let usage = [
        (&["check"][..], "<FILE>"),
        (&["check", "--jsn", "grades.papx"], "--jsn"),
        (&["check", "grades.ppx"], "grades.ppx"),
    ];
    for (args, named) in usage {
        let (code, output) = pappaya(work.dir(), args);
        assert_eq!(code, 64, "{args:?}: {output}");
        assert!(output.contains(named), "{args:?}: {output}");
        assert!(!names_a_code(&output), "{args:?} names a code: {output}");
    }
    for name in ["missing.papx", "bytes.papx", "a\nb.papx"] {
        let (code, output) = pappaya(work.dir(), &["check", name]);
        assert_eq!(code, 66, "{name:?}: {output}");
        let shown = name.replace('\n', "\u{240a}");
        assert!(output.contains(&shown), "{name:?}: {output}");
        assert!(!names_a_code(&output), "{name:?} names a code: {output}");
    }
}

fn table_subcommands(readme: &str) -> Vec<String> {
    let mut found: Vec<String> = table_commands(readme)
        .iter()
        .filter_map(|cell| cell.split_whitespace().nth(1).map(str::to_owned))
        .collect();
    found.sort();
    found.dedup();
    found
}

#[test]
fn the_command_table_lists_exactly_the_subcommands_pappaya_has() {
    let mut commands: Vec<String> = help_commands()
        .into_iter()
        .filter(|command| command != "help")
        .collect();
    commands.sort();
    assert_eq!(table_subcommands(&read("README.md")), commands);
}

fn rust_version() -> String {
    read("Cargo.toml")
        .lines()
        .find_map(|line| line.strip_prefix("rust-version = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .expect("Cargo.toml sets rust-version")
        .to_owned()
}

fn version_problems(text: &str, version: &str) -> Vec<String> {
    let asked: Vec<&str> = text
        .split(" or newer")
        .collect::<Vec<_>>()
        .split_last()
        .map(|(_, before)| before.to_vec())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|before| before.split_whitespace().last())
        .collect();
    if asked.is_empty() {
        return vec!["no version is asked for".to_owned()];
    }
    asked
        .into_iter()
        .filter(|asked| *asked != version)
        .map(|asked| format!("asks for {asked} or newer, not {version}"))
        .collect()
}

#[test]
fn every_version_the_readme_and_contributing_ask_for_is_cargos_rust_version() {
    let version = rust_version();
    for file in ["README.md", "CONTRIBUTING.md"] {
        let problems = version_problems(&read(file), &version);
        assert!(problems.is_empty(), "{file}: {problems:?}");
    }
    let readme = read("README.md");
    assert!(!version_problems(&format!("{readme}\nRust 1.99 or newer.\n"), &version).is_empty());
    assert!(!version_problems("Any Rust will do.", &version).is_empty());
}

fn without_tags(html: &str) -> String {
    let mut text = String::new();
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => text.push(c),
            _ => {}
        }
    }
    text
}

fn first_shown_mention(readme: &str) -> Option<String> {
    let text = without_tags(readme);
    let at = text.find("Pappaya")?;
    Some(text[at..].lines().next().unwrap_or_default().to_owned())
}

#[test]
fn the_readme_marks_the_name_at_its_first_prominent_mention() {
    let rule = "From the project's first public day, material about the project writes the name as Pappaya™, at least at its first prominent mention.";
    for document in ["TRADEMARKS.md", "brand/README.md"] {
        assert!(read(document).contains(rule), "{document}");
    }
    let readme = read("README.md");
    assert!(
        readme.contains("<h1>Pappaya™</h1>"),
        "the heading carries the mark"
    );
    let mention = first_shown_mention(&readme).expect("the README shows the name");
    assert!(
        mention.starts_with("Pappaya™"),
        "first shown mention: {mention}"
    );
    for unmarked in [
        readme.replacen("<h1>Pappaya™</h1>", "<h1>Pappaya</h1>", 1),
        readme.replacen("<h1>Pappaya™</h1>", "<h1>\n  Pappaya</h1>", 1),
    ] {
        assert!(
            !first_shown_mention(&unmarked).is_some_and(|m| m.starts_with("Pappaya™")),
            "{unmarked}"
        );
    }
}

fn top_level_value(form: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}:");
    form.lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .map(|value| value.trim().to_owned())
}

#[test]
fn contributors_get_a_question_form_and_a_public_contact() {
    let mut forms: Vec<String> = tracked_paths()
        .into_iter()
        .filter(|path| path.starts_with(".github/ISSUE_TEMPLATE/"))
        .filter(|path| path.ends_with(".yml") || path.ends_with(".yaml"))
        .filter(|path| !path.ends_with("/config.yml") && !path.ends_with("/config.yaml"))
        .collect();
    forms.sort();
    assert!(
        forms.contains(&".github/ISSUE_TEMPLATE/question.yml".to_owned()),
        "{forms:?}"
    );
    for path in &forms {
        let form = read(path);
        for key in ["name", "description", "body"] {
            assert!(top_level_value(&form, key).is_some(), "{path} has no {key}");
        }
    }
    let question = read(".github/ISSUE_TEMPLATE/question.yml");
    assert_eq!(
        top_level_value(&question, "name").as_deref(),
        Some("Question")
    );
    assert!(question.contains("type: textarea") && question.contains("required: true"));
    let config = read(".github/ISSUE_TEMPLATE/config.yml");
    assert_eq!(
        top_level_value(&config, "blank_issues_enabled").as_deref(),
        Some("false")
    );
    let help = read("README.md");
    assert!(help.contains("[Ask a question or report a problem](https://pappaya.org/about)"));
    assert!(help.contains("[draft pull request](/CONTRIBUTING.md)"));
    assert!(!help.contains("/issues/"));
    assert!(read("CONTRIBUTING.md").contains(
        "The issue templates cover bug reports, feature requests, language proposals and questions."
    ));
}

const MIT_0_PATHS: [&str; 4] = [
    "docs/agents/skill/SKILL.md",
    "examples/",
    ".github/ISSUE_TEMPLATE/",
    ".github/pull_request_template.md",
];

fn is_template(path: &str) -> bool {
    path.starts_with("examples/") || path.to_ascii_lowercase().contains("template")
}

#[test]
fn the_mit_0_licence_names_the_skill_and_every_example_and_template_path() {
    let tracked = tracked_paths();
    let sentence = "which today means the files in `examples/`, `.github/ISSUE_TEMPLATE/` and `.github/pull_request_template.md`";
    for document in [
        "README.md",
        ".github/README.md",
        "CONTRIBUTING.md",
        "examples/README.md",
    ] {
        let text = read(document);
        assert!(text.contains(sentence), "{document}");
        assert!(
            text.contains("The Pappaya skill in `docs/agents/skill/SKILL.md` is also under MIT-0."),
            "{document}"
        );
    }
    for path in MIT_0_PATHS {
        assert!(
            tracked
                .iter()
                .any(|file| file == path || (path.ends_with('/') && file.starts_with(path))),
            "{path} is not tracked"
        );
    }
    for file in tracked.iter().filter(|file| is_template(file)) {
        assert!(
            MIT_0_PATHS
                .iter()
                .any(|path| file == path || (path.ends_with('/') && file.starts_with(path))),
            "{file} is a template outside the MIT-0 paths"
        );
    }
}

fn tracked_paths() -> Vec<String> {
    let output = Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(repo())
        .output()
        .expect("git runs");
    assert!(output.status.success(), "git ls-files fails");
    output
        .stdout
        .split(|b| *b == 0)
        .filter(|path| !path.is_empty())
        .map(text)
        .collect()
}

fn heading_anchors(titles: &[String]) -> Vec<String> {
    let mut anchors: Vec<String> = Vec::new();
    let mut used: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for title in titles {
        let base: String = title
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
            .map(|c| if c == ' ' { '-' } else { c })
            .collect();
        let mut anchor = base.clone();
        while used.contains_key(&anchor) {
            let count = used.entry(base.clone()).or_default();
            *count += 1;
            anchor = format!("{base}-{count}");
        }
        used.insert(anchor.clone(), 0);
        anchors.push(anchor);
    }
    anchors
}

#[test]
fn heading_anchors_follow_github() {
    let anchors = |markdown: &str| heading_anchors(&parse(markdown).headings);
    assert_eq!(
        anchors("# A_b c\n## Usage\n## Usage\n## Usage\n## Two  words?\n"),
        ["a_b-c", "usage", "usage-1", "usage-2", "two--words"]
    );
    assert_eq!(anchors("## Box-9\n\n## Box\n"), ["box-9", "box"]);
    assert_eq!(
        anchors("## Usage\n\n## Usage-2\n\n## Usage\n\n## Usage\n"),
        ["usage", "usage-2", "usage-1", "usage-3"]
    );
    assert_eq!(
        anchors(
            "## Usage ##\n\nSet up\n=====\n\nOne\ntwo\n---\n\n# C#\n\n- item\n---\n\n#hashtag\n\n## [Install](https://example.com)\n\n## The `check` command\n"
        ),
        [
            "usage",
            "set-up",
            "one-two",
            "c",
            "install",
            "the-check-command"
        ]
    );
}

const HEADER: &str = "<div align=\"center\">
  <picture>
    <source media=\"(prefers-color-scheme: dark)\" srcset=\"/brand/Pappaya-Prompt-White.svg\">
    <img src=\"/brand/Pappaya-Prompt-Transparent.svg\" alt=\"Pappaya\" width=\"96\">
  </picture>

  <h1>Pappaya™</h1>

  <p><strong>A programming language you write in English, compiled to strict code that is checked before it runs.</strong></p>

[One-minute demo](#one-minute-demo) | [A first look](#a-first-look) | [Install](#installing-from-source) | [Specification](/spec/pappaya-v0.md) | [Examples](/examples/README.md) | [Contributing](/CONTRIBUTING.md)

</div>
";
const LOGO_FILES: [&str; 2] = [
    "brand/Pappaya-Prompt-White.svg",
    "brand/Pappaya-Prompt-Transparent.svg",
];

fn raw_html_problems(markdown: &str, document: &Document) -> Vec<String> {
    let header = if markdown.starts_with(HEADER) {
        HEADER.len()
    } else {
        0
    };
    let mut problems: Vec<String> = document
        .html
        .iter()
        .filter(|range| range.end > header)
        .map(|range| {
            let tag: String = markdown[range.clone()].chars().take(24).collect();
            format!("raw HTML outside the header block: {tag}")
        })
        .collect();
    let prose: Vec<&str> = document
        .text
        .iter()
        .map(|(_, text)| text.as_str())
        .collect();
    let lowered = prose.join("\n").to_lowercase();
    problems.extend(
        lowered
            .match_indices("http://")
            .map(|_| "an http:// address; use https://".to_owned()),
    );
    problems.extend(
        lowered
            .match_indices("www.")
            .filter(|(at, _)| !lowered[..*at].ends_with("://"))
            .map(|_| "a bare www. address; write it as an https:// link".to_owned()),
    );
    problems
}

fn link_problems(markdown: &str, tracked: &[String]) -> Vec<String> {
    let document = parse(markdown);
    let anchors = heading_anchors(&document.headings);
    let is_tracked = |target: &str| {
        let (path, anchor) = target.split_once('#').unwrap_or((target, ""));
        let trimmed = path.trim_end_matches('/');
        let found = tracked
            .iter()
            .any(|file| file == trimmed || file.starts_with(&format!("{trimmed}/")));
        found
            && (anchor.is_empty()
                || (trimmed.ends_with(".md")
                    && heading_anchors(&parse(&read(trimmed)).headings)
                        .iter()
                        .any(|a| a == anchor)))
    };
    let mut problems = raw_html_problems(markdown, &document);
    problems.extend(
        document
            .definitions
            .iter()
            .map(|label| format!("a reference definition `[{label}]`; write the link inline")),
    );
    problems.extend(document.links.into_iter().filter(|target| {
        if target.starts_with("https://") || target.starts_with("mailto:") {
            false
        } else if let Some(anchor) = target.strip_prefix('#') {
            !anchors.iter().any(|a| a == anchor)
        } else if let Some(path) = target.strip_prefix('/') {
            path.is_empty() || !is_tracked(path)
        } else {
            true
        }
    }));
    problems
}

#[test]
fn the_github_front_page_is_the_root_readme_and_every_link_resolves_from_both() {
    let root = fs::read(repo().join("README.md")).expect("README.md");
    let github = fs::read(repo().join(".github/README.md")).expect(".github/README.md");
    assert!(
        root == github,
        ".github/README.md is not a copy of README.md"
    );
    let tracked = tracked_paths();
    let readme = read("README.md");
    assert!(
        readme.starts_with(HEADER),
        "the README opens with the header block"
    );
    for file in LOGO_FILES {
        assert!(tracked.iter().any(|path| path == file), "{file} is tracked");
    }
    let problems = link_problems(&readme, &tracked);
    assert!(
        problems.is_empty(),
        "links that do not resolve from both: {problems:?}"
    );
    for (from, to) in [
        ("](/CONTRIBUTING.md)", "](CONTRIBUTING.md)"),
        ("](/CONTRIBUTING.md)", "](/CONTRIBUTE.md)"),
        ("](/CONTRIBUTING.md)", "](/target/debug/pappaya)"),
        ("](#a-first-look)", "](#a-last-look)"),
        ("](#a-first-look)", "](#grades)"),
        ("](/CONTRIBUTING.md)", "](/CONTRIBUTING.md#no-such-heading)"),
        (
            "](/spec/pappaya-v0.md)",
            "](/spec/pappaya-v0.md#missing-anchor)",
        ),
        (
            "srcset=\"/brand/Pappaya-Prompt-White.svg\"",
            "srcset=\"/brand/Pappaya-Prompt-White.svg 1x, /brand/Pappaya-Missing.svg 2x\"",
        ),
        ("srcset=\"/brand/", "srcset=\"brand/"),
        (
            " srcset=\"/brand/Pappaya-Prompt-White.svg\"",
            "\nsrcset=\"/brand/Pappaya-Missing.svg\"",
        ),
        (
            "src=\"/brand/Pappaya-Prompt-Transparent.svg\"",
            "SRC='/brand/Pappaya-Missing.svg'",
        ),
        (
            "src=\"/brand/Pappaya-Prompt-Transparent.svg\"",
            "src = /brand/Pappaya-Missing.svg",
        ),
    ] {
        let mutant = readme.replacen(from, to, 1);
        assert_ne!(mutant, readme, "{from} is in README.md");
        assert!(!link_problems(&mutant, &tracked).is_empty(), "{to} passes");
    }
    for extra in [
        "<a href=\"CONTRIBUTING.md\">Contributing</a>\n",
        "<a HREF='/Missing.md'>Missing</a>\n",
        "<a\nhref=\"/Missing.md\">Missing</a>\n",
        "<a href='/NO-SUCH-FILE.md'>Broken</a>\n",
        "<a href=\"/CONTRIBUTING.md\">Contributing</a>\n",
        "<img src=\"/brand/Pappaya-Prompt-White.svg\" alt=\"\">\n",
        "<pre>pappaya chekc grades.papx</pre>\n",
        "<kbd>pappaya chekc</kbd>\n",
        "<samp>pappaya chekc</samp>\n",
        "<!-- note -->\n",
        "Line<br>break.\n",
        "See <http://example.com>.\n",
        "See http://example.com for more.\n",
        "[guide]: CONTRIBUTING.md\n",
        "[binary]: /target/debug/pappaya\n",
    ] {
        let mutant = format!("{readme}\n{extra}");
        assert!(
            !link_problems(&mutant, &tracked).is_empty(),
            "{extra} passes"
        );
    }
}

#[test]
fn links_in_code_and_anchors_follow_github() {
    let tracked = tracked_paths();
    for fine in [
        "Write `[text](url)` for a link.\n",
        "Write `<kbd>` or `http://x` in code.\n",
        "# A_b\n\nSee [it](#a_b).\n",
        "## Usage\n\n## Usage\n\nSee [the second](#usage-1).\n",
        "See <https://example.com>.\n",
        "See [the site](https://www.example.com/).\n",
        "## Usage ##\n\nSee [it](#usage).\n",
        "Set up\n======\n\nSee [it](#set-up).\n",
        "Notes\n-----\n\nSee [it](#notes).\n",
        "Write `a`\nand `b` here.\n",
        "> Write `<kbd>\nx` as code.\n",
        "> Write the tag\n`<kbd>` as code.\n",
        "## [Install](https://example.com)\n\nSee [it](#install).\n",
        "## Box-9\n\n## Box\n\nSee [Box](#box) and [nine](#box-9).\n",
    ] {
        assert_eq!(
            link_problems(fine, &tracked),
            Vec::<String>::new(),
            "{fine}"
        );
    }
    for broken in [
        "## Usage\n\n## Usage\n\nSee [a third](#usage-2).\n",
        "## Box-9\n\n## Box\n\nSee [Box](#box-1).\n",
        "Write [text](url) for a link.\n",
        "Start `open\n \n[y](/missing.md) and close` end.\n",
        "Start `open\n# Heading\n[y](/missing.md) and close` end.\n",
        "Start `open\n- item [y](/missing.md) and close` end.\n",
        "Start `open\n```text\nx\n```\n<a href=\"/missing.md\">x</a> close` end.\n",
        "\\` <a href=\"/missing.md\">x</a> `\n",
        "Start `open\n***\n[y](/missing.md) and close` end.\n",
        "| a | b` |\n|---|---|\n| [y](/missing.md) | c` |\n",
        "> Press\n<kbd>x</kbd> here.\n",
        "Unused.\n\n[guide]: /CONTRIBUTING.md\n",
        "See www.example.com for more.\n",
        "See HTTP://example.com for more.\n",
        "See <Http://example.com>.\n",
    ] {
        assert!(!link_problems(broken, &tracked).is_empty(), "{broken}");
    }
}

#[test]
fn the_code_finder_sees_codes_and_nothing_else() {
    assert!(names_a_code("x.papx:5:5: E0105 (R7) this match"));
    assert!(!names_a_code(
        "pappaya: cannot read x.papx: No such file (os error 2)"
    ));
}
