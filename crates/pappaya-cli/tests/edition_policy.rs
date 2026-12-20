mod command;
mod common;
mod root;
mod spec_part;

use std::fs;
use std::process::Output;
use std::sync::LazyLock;

use command::pappaya;
use common::{Scratch, text};
use pappaya_check::{
    BuiltinReturns, BuiltinSlot, LaterBuiltin, builtin_function_names, with_later_builtins,
};
use pappaya_cli::commands::{EXIT_REJECTED, EXIT_UNREADABLE, EXIT_USAGE};
use pappaya_cli::conformance::{parse_expectation, run_case, spec_codes};
use pappaya_diag::rules::{CORE, ENGLISH, Reference, Registry};
use pappaya_interp::EXIT_SUCCESS;
use pappaya_syntax::ast::Mode;
use pappaya_syntax::lexer::{Tok, lex};
use regex::Regex;
use root::repo_root;
use spec_part::{Placement, Rendered, cell, command_names, help, read, rendered, said_in};

const CORE_CHAPTER: &str = "spec/pappaya-v0.md";
const EDITIONS_DOCUMENT: &str = "spec/editions-v0.md";
const ENGLISH_CHAPTER: &str = "spec/english-v0.md";
const TITLE: &str = "Editions";
const AFTER: &str = "Upgrades";
const LIMITS: &str = "Limits";
const POINT_COLUMNS: [&str; 3] = ["Topic", "Policy", "Today"];
const EXAMPLE_COLUMNS: [&str; 4] = ["Example", "Command", "Outcome", "Today"];
const TODAY: &str = "Today";
const MECHANISM: &str = "edition enforcement";
const THIS_TEST: &str = "crates/pappaya-cli/tests/edition_policy.rs";
const TWICE_CASE: &str = "conformance/r11-top-level/own-function-named-like-a-later-built-in";
const TWICE_HEAD: &str = "function twice(n: Int) -> Int";
const TWICE_BODY: &str = "return n + 1;";
const TWICE_CALL: &str = "twice(3)";
const TWICE_OUTPUT: &str = "stdout: 4\\n";
const TWICE_EXPECTATION: &str = "rule: R11\nexpect: exit 0\nstdout: 4\\n\n";
const OLD_NAME: &str = "twice";
const NEW_NAME: &str = "own_twice";
const SUM_FILE: &str = "sum.pap";
const SUM_OUTPUT: &str = "55\n";
const MISSING_FILE: &str = "missing.pap";
const EDITION_FLAG: &str = "--edition";
const EXAMPLE_COMMANDS: [&str; 2] = ["check", "run"];
const LATER_EDITION_RULE: &str = "A later built-in can become reserved only in a later edition, with a migration a program opts into.";
const E0113_ROW: &str = "| E0113 | R11 |";
const SUM_SENTENCES: [&str; 4] = [
    "Start the total at 0.",
    "For each number from 1 to 10:",
    "1. Add the number to the total.",
    "Say the total.",
];
const CITED: [(&str, &str); 7] = [
    ("R8", "**R8 Statements.**"),
    ("R11", "**R11 Top level.**"),
    ("R16", "**R16 Diagnostics.**"),
    ("R18", "**R18 Handles.**"),
    ("R19", "**R19 Exit status.**"),
    ("E12", "**E12 Say-back.**"),
    ("E15", "**E15 Diagnostics.**"),
];

const TWICE: LaterBuiltin = LaterBuiltin {
    name: OLD_NAME,
    params: &[(Mode::Read, BuiltinSlot::Int)],
    returns: BuiltinReturns::Int,
    definition: "function twice(n: Int) -> Int {\n    return n * 2;\n}\n",
};

static RULE_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b[SRE][0-9]{1,2}\b").expect("a pattern"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Table {
    Points,
    Examples,
}

impl Table {
    fn columns(self) -> &'static [&'static str] {
        match self {
            Table::Points => &POINT_COLUMNS,
            Table::Examples => &EXAMPLE_COLUMNS,
        }
    }

    fn header(self) -> String {
        format!("| {} |", self.columns().join(" | "))
    }

    fn separator(self) -> String {
        format!("|{}", "---|".repeat(self.columns().len()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Problem {
    NoPart,
    PartRepeated,
    PartOutOfPlace,
    Html(String),
    NoTable(Table),
    Rows(Table, Vec<String>),
    Cell(&'static str, &'static str, String),
    Unsaid(&'static str, String),
    Unstated(String),
    RuleUnresolved(String),
    RuleNotExpected(String),
    RuleMoved(&'static str),
    ReadAsCode(String),
    CodeRule,
    NoCase,
}

impl Problem {
    fn is(&self, expected: &Problem) -> bool {
        match (self, expected) {
            (Problem::Rows(found, _), Problem::Rows(wanted, _)) => found == wanted,
            (Problem::Html(_), Problem::Html(_)) => true,
            _ => self == expected,
        }
    }
}

enum Want {
    Exact(String),
    Phrases(Vec<String>),
}

struct Row {
    name: &'static str,
    cells: Vec<Want>,
}

fn said(phrases: &[&str]) -> Vec<String> {
    phrases.iter().map(|phrase| phrase.to_string()).collect()
}

fn pending() -> String {
    format!("not yet enforced: {MECHANISM}")
}

fn point(name: &'static str, phrases: Vec<String>) -> Row {
    Row {
        name,
        cells: vec![Want::Phrases(phrases), Want::Exact(pending())],
    }
}

fn example(name: &'static str, command: &str, outcome: String) -> Row {
    Row {
        name,
        cells: vec![
            Want::Exact(command.to_string()),
            Want::Exact(outcome),
            Want::Exact(pending()),
        ],
    }
}

fn points() -> Vec<Row> {
    vec![
        point(
            "Frozen",
            said(&[
                "Within an edition these never change: the English and strict code it accepts and refuses",
                "what each accepted program means",
                "its order of evaluation (R8)",
                "each diagnostic and run-time code with its rule (R16)",
                "which refusal of an English program comes first and the order of the rest (E15.3)",
                "the field names of the versioned diagnostic format and of `check --json` (`spec/diagnostics-v1.md`)",
                "the say-back (E12)",
                "what a run shows: its standard output, standard error, exit status (R19) and the files it writes",
                "Message wording is not frozen: any release may reword a message, but not its code or rule.",
            ]),
        ),
        point(
            "Selection",
            said(&[
                "As with `rustc`, every command takes `--edition N`",
                "at most once",
                "on `run` before the file, since what follows the file is the program's (R18)",
                "a manifest may supply the edition later",
                "A program that names no edition is edition 0, and so is every file written before editions exist.",
            ]),
        ),
        point(
            "Corpus",
            said(&[
                "The frozen corpus of edition N is every accepted and refused case under `conformance/` and `spec/english-conformance/`, every guide program and every example",
                "as they stand in the release that ships edition N",
                "copied to a folder of its own with a SHA-256 list of its inputs and expected outcomes",
                "Nothing in it changes after that release.",
            ]),
        ),
        point(
            "Compatibility",
            said(&[
                "A compiler supports edition N when, run with `--edition N` on edition N's corpus, it reproduces the outcomes recorded when edition N shipped",
                "byte for byte apart from message wording",
            ]),
        ),
        point(
            "Unknown edition",
            vec![
                "Naming an edition the compiler does not support is a usage error".to_string(),
                format!("status {EXIT_USAGE} as for every usage error"),
                "whose message lists the supported editions".to_string(),
                "nothing is read or run".to_string(),
            ],
        ),
        point(
            "Migration",
            said(&[
                "Deprecation and migration are opt-in",
                "a form keeps its meaning in every edition that has it",
                "a later edition may refuse it only with a fix (R16) whose edits rewrite the program to mean the same there",
                "An item named like a built-in that a later edition reserves (R11) is such a form.",
            ]),
        ),
    ]
}

fn examples() -> Vec<Row> {
    vec![
        example(
            "Selection, accepted",
            "`pappaya run sum.pap` and `pappaya run --edition 0 sum.pap`",
            format!(
                "the same standard output, standard error and status, byte for byte: `55`, nothing and {EXIT_SUCCESS}"
            ),
        ),
        example(
            "Selection, refused",
            "`pappaya check --edition 0 --edition 0 sum.pap`",
            format!(
                "a usage error, status {EXIT_USAGE}, for `--edition` given twice; nothing is read"
            ),
        ),
        example(
            "Unknown edition, accepted",
            "`pappaya check --edition 0 sum.pap`",
            format!("status {EXIT_SUCCESS}, as `pappaya check sum.pap` gives"),
        ),
        example(
            "Unknown edition, refused",
            "`pappaya run --edition 99 missing.pap`, where no `missing.pap` exists",
            format!(
                "a usage error, status {EXIT_USAGE}, whose message lists the supported editions, `0`; the missing file is never read, so it is not reported"
            ),
        ),
        example(
            "Migration, accepted",
            "`pappaya run --edition 0 twice.papx`, with or without edition 1, and `pappaya run --edition 1 twice.papx` with the fix below applied",
            format!("`4` and status {EXIT_SUCCESS} each time"),
        ),
        example(
            "Migration, refused",
            "`pappaya check --edition 1 twice.papx`",
            format!(
                "`E0113` (R11), status {EXIT_REJECTED}, with a fix that renames the program's `{OLD_NAME}`, and its call, to `{NEW_NAME}`"
            ),
        ),
    ]
}

fn stated() -> Vec<String> {
    let mut phrases = said(&[
        "An edition is a numbered version of the language: a program is checked, run and built under one edition, and keeps its behaviour under every later compiler that supports that edition.",
        "This specification describes edition 0, the only edition so far.",
        "Edition 0 adopts E15's list of every refusal, its cap and its fix line. The Frozen row covers these as part of edition 0. Enforcing that freeze is separate from reporting refusals.",
        "A row whose Today cell says \"not yet enforced\" does not hold today; the cell names the work that brings it.",
        "which print `55`",
        "and edition 1, a future edition that reserves R11's test-only built-in `twice`.",
        "every Topic, Example, Command, Outcome and Today cell must match its text in full, and every policy must keep its phrases.",
        "It also shows what holds today, with no edition named: no command's help lists `--edition`",
    ]);
    phrases.push(format!(
        "Until {MECHANISM} is implemented, the command line has no flag that selects an edition, so every program is edition 0."
    ));
    phrases.push(format!("The examples use `{SUM_FILE}`, the sentences "));
    phrases.extend(SUM_SENTENCES.iter().map(|sentence| format!("`{sentence}`")));
    phrases.push(format!(
        "`twice.papx`, the case `{TWICE_CASE}`, which defines `{TWICE_HEAD}` returning `n + 1` and prints `4`"
    ));
    phrases.push(format!(
        "Edition 1, its `E0113` and the fix that renames `{OLD_NAME}` are future behaviour, examples of what {MECHANISM} brings."
    ));
    phrases.push(reads_this_part());
    phrases.push(format!(
        "`pappaya check {SUM_FILE}` gives status {EXIT_SUCCESS} and `pappaya run {SUM_FILE}` prints `55` and nothing else"
    ));
    phrases.push(format!(
        "a missing file gives status {EXIT_UNREADABLE}, not the usage status"
    ));
    phrases.push(format!(
        "`twice.papx` prints `4` with and without the test-only `{OLD_NAME}`, both as it is and after a rewrite the test supplies, renaming `{OLD_NAME}` to `{NEW_NAME}`, in place of the fix {MECHANISM} adds."
    ));
    phrases
}

fn reads_this_part() -> String {
    format!(
        "`{THIS_TEST}` reads this part as rendered Markdown, in which HTML is refused, and fails if the part, a table, a row or a cell is missing, hidden, out of place or changed"
    )
}

fn part(text: &str) -> Result<&str, Problem> {
    spec_part::part(text, TITLE, None, Some(AFTER)).map_err(|placement| match placement {
        Placement::Missing => Problem::NoPart,
        Placement::Repeated => Problem::PartRepeated,
        Placement::OutOfPlace => Problem::PartOutOfPlace,
    })
}

fn rows(shown: &Rendered, table: Table) -> Result<&[Vec<String>], Problem> {
    spec_part::rows(shown, table.columns()).ok_or(Problem::NoTable(table))
}

fn table_problems(shown: &Rendered, table: Table, expected: &[Row]) -> Vec<Problem> {
    let rows = match rows(shown, table) {
        Ok(rows) => rows,
        Err(problem) => return vec![problem],
    };
    let mut found = Vec::new();
    let names: Vec<String> = rows.iter().map(|row| cell(row, 0).to_string()).collect();
    if !names
        .iter()
        .map(String::as_str)
        .eq(expected.iter().map(|row| row.name))
    {
        found.push(Problem::Rows(table, names));
    }
    for row in rows {
        let Some(want) = expected.iter().find(|want| want.name == cell(row, 0)) else {
            continue;
        };
        for (at, wanted) in want.cells.iter().enumerate() {
            let shown = cell(row, at + 1);
            match wanted {
                Want::Exact(full) if shown != full => found.push(Problem::Cell(
                    want.name,
                    table.columns()[at + 1],
                    shown.to_string(),
                )),
                Want::Exact(_) => {}
                Want::Phrases(phrases) => found.extend(
                    phrases
                        .iter()
                        .filter(|phrase| !said_in(shown, phrase))
                        .map(|phrase| Problem::Unsaid(want.name, phrase.clone())),
                ),
            }
        }
    }
    found
}

fn rule_problems(core: &str, section: &str) -> Vec<Problem> {
    let english = read(ENGLISH_CHAPTER);
    let registry = match Registry::read(&[(CORE, core), (ENGLISH, &english)]) {
        Ok(registry) => registry.with_reservations(),
        Err(duplicate) => return vec![Problem::RuleUnresolved(duplicate.to_string())],
    };
    let mut cited: Vec<&str> = RULE_ID
        .find_iter(section)
        .map(|found| found.as_str())
        .collect();
    cited.sort_unstable();
    cited.dedup();
    let mut found = Vec::new();
    for id in cited {
        let reference = Reference {
            source: EDITIONS_DOCUMENT,
            within: Some(CORE),
            text: id,
        };
        if registry.resolve(&reference).is_err() {
            found.push(Problem::RuleUnresolved(id.to_string()));
        }
        match CITED.iter().find(|(known, _)| *known == id) {
            None => found.push(Problem::RuleNotExpected(id.to_string())),
            Some((known, heading)) => {
                let headed = |chapter: &str| chapter.lines().any(|line| line.starts_with(heading));
                if !headed(core) && !headed(&english) {
                    found.push(Problem::RuleMoved(known));
                }
            }
        }
    }
    found
}

fn twice_case_problem(source: Option<&str>, expectation: Option<&str>) -> Option<Problem> {
    let defined = source.is_some_and(|source| {
        source.contains(TWICE_HEAD) && source.contains(TWICE_BODY) && source.contains(TWICE_CALL)
    });
    let prints = expectation.is_some_and(|expectation| expectation.contains(TWICE_OUTPUT));
    (!defined || !prints).then_some(Problem::NoCase)
}

fn repository_file(relative: &str) -> Option<String> {
    fs::read_to_string(repo_root().join(relative)).ok()
}

fn problems(core: &str, text: &str) -> Vec<Problem> {
    let section = match part(text) {
        Ok(section) => section,
        Err(problem) => return vec![problem],
    };
    let shown = rendered(section);
    let mut found: Vec<Problem> = shown.html.iter().cloned().map(Problem::Html).collect();
    found.extend(table_problems(&shown, Table::Points, &points()));
    found.extend(table_problems(&shown, Table::Examples, &examples()));
    for phrase in stated() {
        if !shown
            .paragraphs
            .iter()
            .any(|paragraph| said_in(paragraph, &phrase))
        {
            found.push(Problem::Unstated(phrase));
        }
    }
    if !core.contains(LATER_EDITION_RULE) {
        found.push(Problem::Unstated(LATER_EDITION_RULE.to_string()));
    }
    if !core.lines().any(|line| line.starts_with(E0113_ROW)) {
        found.push(Problem::CodeRule);
    }
    found.extend(rule_problems(core, section));
    found.extend(
        spec_codes(section)
            .into_iter()
            .map(|(code, rule)| Problem::ReadAsCode(format!("{code} {rule}"))),
    );
    found.extend(twice_case_problem(
        repository_file(&format!("{TWICE_CASE}.papx")).as_deref(),
        repository_file(&format!("{TWICE_CASE}.expect")).as_deref(),
    ));
    found
}

fn sum_program() -> String {
    SUM_SENTENCES
        .map(|sentence| format!("{sentence}\n"))
        .concat()
}

fn ran_in(scratch: &Scratch, words: &[&str]) -> Output {
    pappaya()
        .args(words)
        .current_dir(scratch.dir())
        .output()
        .expect("pappaya runs")
}

fn renamed(source: &str) -> String {
    source.replace(OLD_NAME, NEW_NAME)
}

fn names(source: &str) -> Vec<String> {
    lex(source)
        .expect("the program lexes")
        .into_iter()
        .filter_map(|token| match token.tok {
            Tok::Ident(name) => Some(name),
            _ => None,
        })
        .collect()
}

#[test]
fn the_editions_document_states_the_edition_policy_with_its_examples() {
    let found = problems(&read(CORE_CHAPTER), &read(EDITIONS_DOCUMENT));
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn no_command_has_an_edition_flag_today() {
    let commands = command_names();
    assert!(
        EXAMPLE_COMMANDS
            .iter()
            .all(|wanted| commands.iter().any(|name| name == wanted)),
        "{commands:?}"
    );
    let every = std::iter::once(Vec::new()).chain(commands.iter().map(|name| vec![name.as_str()]));
    for words in every {
        let shown = help(&words);
        assert!(
            !shown.contains(EDITION_FLAG),
            "`pappaya {} --help` lists {EDITION_FLAG}: bring the Editions part's Today cells up to date\n{shown}",
            words.join(" ")
        );
    }
}

#[test]
fn sum_pap_gives_what_the_selection_examples_say_with_no_edition_named() {
    let scratch = Scratch::new();
    scratch.file(SUM_FILE, &sum_program());
    let run = ran_in(&scratch, &["run", SUM_FILE]);
    assert_eq!(
        (
            run.status.code(),
            text(&run.stdout).as_str(),
            text(&run.stderr).as_str()
        ),
        (Some(i32::from(EXIT_SUCCESS)), SUM_OUTPUT, "")
    );
    let check = ran_in(&scratch, &["check", SUM_FILE]);
    assert_eq!(check.status.code(), Some(i32::from(EXIT_SUCCESS)));
}

#[test]
fn a_missing_file_gives_its_own_status() {
    assert_ne!(EXIT_UNREADABLE, EXIT_USAGE);
    let output = ran_in(&Scratch::new(), &["run", MISSING_FILE]);
    assert_eq!(output.status.code(), Some(i32::from(EXIT_UNREADABLE)));
    assert!(text(&output.stderr).contains(MISSING_FILE));
}

#[test]
fn twice_papx_prints_4_before_and_after_the_rename() {
    let source = read(&format!("{TWICE_CASE}.papx"));
    let prints_4 = parse_expectation(TWICE_EXPECTATION).expect("an expectation");
    for program in [source.clone(), renamed(&source)] {
        assert_eq!(run_case(&program, &prints_4), Ok(()), "{program}");
        assert_eq!(
            with_later_builtins(&[TWICE], || run_case(&program, &prints_4)),
            Ok(()),
            "{program}"
        );
    }
}

#[test]
fn the_rename_changes_the_definition_and_its_call_and_nothing_else() {
    let source = read(&format!("{TWICE_CASE}.papx"));
    let before = names(&source);
    let after = names(&renamed(&source));
    let swapped = |name: &String| {
        if name == OLD_NAME {
            NEW_NAME.to_string()
        } else {
            name.clone()
        }
    };
    assert_eq!(before.iter().filter(|name| *name == OLD_NAME).count(), 2);
    assert_eq!(after, before.iter().map(swapped).collect::<Vec<_>>());
    assert_eq!(renamed(&source).replace(NEW_NAME, OLD_NAME), source);
    assert!(builtin_function_names().all(|name| name != NEW_NAME && name != OLD_NAME));
}

#[test]
fn the_case_the_migration_rows_use_must_define_twice_and_print_4() {
    let source = read(&format!("{TWICE_CASE}.papx"));
    let expectation = read(&format!("{TWICE_CASE}.expect"));
    assert_eq!(twice_case_problem(Some(&source), Some(&expectation)), None);
    for (source, expectation) in [
        (None, Some(expectation.clone())),
        (Some(source.clone()), None),
        (
            Some(source.replace(TWICE_BODY, "return n * 3;")),
            Some(expectation.clone()),
        ),
        (
            Some(source.clone()),
            Some(expectation.replace(TWICE_OUTPUT, "stdout: 6\\n")),
        ),
    ] {
        assert_eq!(
            twice_case_problem(source.as_deref(), expectation.as_deref()),
            Some(Problem::NoCase)
        );
    }
}

#[test]
fn a_phrase_is_said_only_as_whole_words() {
    assert!(said_in("status 64, as for", "status 64"));
    assert!(said_in("(R8)", "(R8)"));
    assert!(!said_in("status 640", "status 64"));
    assert!(!said_in("message wordings", "message wording"));
    assert!(!said_in("unstated", "stated"));
}

fn changed(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "the mutation cannot find {from:?}");
    text.replacen(from, to, 1)
}

fn in_part(text: &str, from: &str, to: &str) -> String {
    let section = part(text).expect("the part");
    assert!(
        section.contains(from),
        "the mutation cannot find {from:?} in the part"
    );
    text.replacen(section, &section.replacen(from, to, 1), 1)
}

fn line_in_part<'t>(text: &'t str, start: &str) -> &'t str {
    let section = part(text).expect("the part");
    section
        .lines()
        .find(|line| line.starts_with(start))
        .unwrap_or_else(|| panic!("no line starts with {start:?}"))
}

fn row_line<'t>(text: &'t str, name: &str) -> &'t str {
    line_in_part(text, &format!("| {name} |"))
}

fn row_with_today(line: &str, today: &str) -> String {
    let kept = line
        .trim_end()
        .strip_suffix(" |")
        .and_then(|rest| rest.rsplit_once(" | "))
        .map(|(kept, _)| kept)
        .expect("a row with a Today cell");
    format!("{kept} | {today} |")
}

fn example_table(text: &str) -> String {
    let mut lines = vec![Table::Examples.header(), Table::Examples.separator()];
    lines.extend(
        examples()
            .iter()
            .map(|row| row_line(text, row.name).to_string()),
    );
    lines.join("\n")
}

fn generated(text: &str, table: Table, row: &Row) -> Vec<(String, String, Problem)> {
    let line = row_line(text, row.name).to_string();
    let mut mutants = vec![
        (
            format!("the row {} deleted", row.name),
            changed(text, &format!("{line}\n"), ""),
            Problem::Rows(table, Vec::new()),
        ),
        (
            format!("the row {} marked enforced", row.name),
            changed(text, &line, &row_with_today(&line, "enforced")),
            Problem::Cell(row.name, TODAY, "enforced".to_string()),
        ),
    ];
    for (at, want) in row.cells.iter().enumerate() {
        let column = table.columns()[at + 1];
        match want {
            Want::Exact(full) => {
                let longer = format!("{full}, or later");
                mutants.push((
                    format!("the {column} cell of {} given more words", row.name),
                    changed(
                        text,
                        &line,
                        &line.replacen(&format!("| {full} |"), &format!("| {longer} |"), 1),
                    ),
                    Problem::Cell(row.name, column, longer),
                ));
            }
            Want::Phrases(phrases) => {
                for phrase in phrases {
                    mutants.push((
                        format!("{phrase:?} dropped from {}", row.name),
                        changed(text, &line, &line.replacen(phrase.as_str(), "", 1)),
                        Problem::Unsaid(row.name, phrase.clone()),
                    ));
                }
            }
        }
    }
    mutants
}

#[test]
fn the_spec_test_fails_when_the_part_a_row_or_a_cell_goes_hides_or_drifts() {
    let core = read(CORE_CHAPTER);
    let text = read(EDITIONS_DOCUMENT);
    assert_eq!(problems(&core, &text), []);
    let section = part(&text).expect("the part").to_string();
    let without_part = text.replacen(&section, "", 1);
    let selection = row_line(&text, "Selection").to_string();
    let corpus = row_line(&text, "Corpus").to_string();
    let accepted = row_line(&text, "Selection, accepted").to_string();
    let refused = row_line(&text, "Selection, refused").to_string();
    let frozen = row_line(&text, "Frozen").to_string();
    let unknown = row_line(&text, "Unknown edition").to_string();
    let compatibility = row_line(&text, "Compatibility").to_string();
    let unknown_refused = row_line(&text, "Unknown edition, refused").to_string();
    let closing = line_in_part(&text, &format!("`{THIS_TEST}`")).to_string();
    let table = example_table(&text);
    let first_sentence = "This specification describes edition 0, the only edition so far.";
    let points_header = Table::Points.header();
    let examples_header = Table::Examples.header();
    let mut mutants: Vec<(String, String, Problem)> = vec![
        ("the part deleted".into(), without_part.clone(), Problem::NoPart),
        (
            "the part given twice".into(),
            text.replacen(&section, &format!("{section}{section}"), 1),
            Problem::PartRepeated,
        ),
        (
            "the part hidden in an HTML comment".into(),
            text.replacen(&section, &format!("<!--\n{section}-->\n\n"), 1),
            Problem::NoPart,
        ),
        (
            "the Limits put before the part".into(),
            changed(
                &text,
                &format!("## {TITLE}\n"),
                &format!("## {LIMITS}\n\n## {TITLE}\n"),
            ),
            Problem::PartOutOfPlace,
        ),
        (
            "the part moved after the Upgrades".into(),
            format!("{without_part}\n{}", section.trim_end()),
            Problem::PartOutOfPlace,
        ),
        (
            "the points header changed".into(),
            changed(&text, &points_header, "| Topic | Rule | Today |"),
            Problem::NoTable(Table::Points),
        ),
        (
            "the points header read as a row of the code table".into(),
            changed(&text, &points_header, "| Point | Policy | Today |"),
            Problem::ReadAsCode("Point Policy".into()),
        ),
        (
            "the examples header changed".into(),
            changed(&text, &examples_header, "| Example | Command | Today |"),
            Problem::NoTable(Table::Examples),
        ),
        (
            "the examples table hidden in an HTML comment".into(),
            changed(&text, &table, &format!("<!--\n{table}\n-->")),
            Problem::NoTable(Table::Examples),
        ),
        (
            "an example row hidden in an HTML comment".into(),
            changed(&text, &refused, &format!("<!-- {refused} -->")),
            Problem::Rows(Table::Examples, Vec::new()),
        ),
        (
            "a stated sentence hidden in an HTML comment".into(),
            in_part(&text, first_sentence, &format!("<!-- {first_sentence} -->")),
            Problem::Html(String::new()),
        ),
        (
            "the closing paragraph moved into a code block".into(),
            changed(&text, &closing, &format!("```\n{closing}\n```")),
            Problem::Unstated(reads_this_part()),
        ),
        (
            "the success status 0 written 02".into(),
            changed(
                &text,
                &accepted,
                &accepted.replace("nothing and 0 |", "nothing and 02 |"),
            ),
            Problem::Cell(
                "Selection, accepted",
                "Outcome",
                format!(
                    "the same standard output, standard error and status, byte for byte: `55`, nothing and {EXIT_SUCCESS}2"
                ),
            ),
        ),
        (
            "two points swapped".into(),
            changed(
                &text,
                &format!("{selection}\n{corpus}"),
                &format!("{corpus}\n{selection}"),
            ),
            Problem::Rows(Table::Points, Vec::new()),
        ),
        (
            "two examples swapped".into(),
            changed(
                &text,
                &format!("{accepted}\n{refused}"),
                &format!("{refused}\n{accepted}"),
            ),
            Problem::Rows(Table::Examples, Vec::new()),
        ),
        (
            "a seventh point".into(),
            changed(
                &text,
                &format!("{corpus}\n"),
                &format!("{corpus}\n| Versions | Packages keep their versions. | {} |\n", pending()),
            ),
            Problem::Rows(Table::Points, Vec::new()),
        ),
        (
            "a point without its Today cell".into(),
            changed(
                &text,
                &frozen,
                frozen
                    .trim_end()
                    .strip_suffix(&format!(" {} |", pending()))
                    .expect("the Frozen row ends with its Today cell"),
            ),
            Problem::Cell("Frozen", TODAY, String::new()),
        ),
        (
            "an example's Today cell without its work".into(),
            changed(
                &text,
                &unknown_refused,
                &row_with_today(&unknown_refused, "not yet enforced"),
            ),
            Problem::Cell(
                "Unknown edition, refused",
                TODAY,
                "not yet enforced".into(),
            ),
        ),
        (
            "the usage status changed".into(),
            changed(&text, &unknown, &unknown.replace("status 64", "status 65")),
            Problem::Unsaid(
                "Unknown edition",
                format!("status {EXIT_USAGE} as for every usage error"),
            ),
        ),
        (
            "the default edition changed".into(),
            changed(
                &text,
                &selection,
                &selection.replace("is edition 0", "is edition 1"),
            ),
            Problem::Unsaid(
                "Selection",
                "A program that names no edition is edition 0, and so is every file written before editions exist.".into(),
            ),
        ),
        (
            "message wording frozen".into(),
            changed(
                &text,
                &frozen,
                &frozen.replace("Message wording is not frozen", "Message wording is frozen"),
            ),
            Problem::Unsaid(
                "Frozen",
                "Message wording is not frozen: any release may reword a message, but not its code or rule.".into(),
            ),
        ),
        (
            "a policy phrase run into a longer word".into(),
            changed(
                &text,
                &compatibility,
                &compatibility.replace("message wording", "message wordings"),
            ),
            Problem::Unsaid(
                "Compatibility",
                "byte for byte apart from message wording".into(),
            ),
        ),
        (
            "a rule cited under another number".into(),
            changed(&text, &frozen, &frozen.replace("(R8)", "(R9)")),
            Problem::RuleNotExpected("R9".into()),
        ),
        (
            "a reserved rule cited".into(),
            changed(&text, &frozen, &frozen.replace("(R8)", "(R13)")),
            Problem::RuleUnresolved("R13".into()),
        ),
        (
            "a sentence of sum.pap changed".into(),
            in_part(&text, "`For each number from 1 to 10:`", "`For each number from 1 to 11:`"),
            Problem::Unstated(format!("`{}`", SUM_SENTENCES[1])),
        ),
        (
            "another case named for twice.papx".into(),
            in_part(&text, &format!("`{TWICE_CASE}`"), "`conformance/r11-top-level/builtin-name`"),
            Problem::Unstated(format!(
                "`twice.papx`, the case `{TWICE_CASE}`, which defines `{TWICE_HEAD}` returning `n + 1` and prints `4`"
            )),
        ),
    ];
    let core_mutants: Vec<(String, String, Problem)> = vec![
        (
            "a cited rule renamed".into(),
            changed(&core, "**R8 Statements.**", "**R8 Steps.**"),
            Problem::RuleMoved("R8"),
        ),
        (
            "the later-edition sentence of R11 dropped".into(),
            changed(&core, LATER_EDITION_RULE, ""),
            Problem::Unstated(LATER_EDITION_RULE.into()),
        ),
        (
            "E0113 given another rule".into(),
            changed(&core, E0113_ROW, "| E0113 | R3 |"),
            Problem::CodeRule,
        ),
    ];
    for (table, rows) in [(Table::Points, points()), (Table::Examples, examples())] {
        for row in &rows {
            mutants.extend(generated(&text, table, row));
        }
    }
    for phrase in stated() {
        mutants.push((
            format!("{phrase:?} dropped"),
            in_part(&text, &phrase, ""),
            Problem::Unstated(phrase.clone()),
        ));
    }
    let every = mutants
        .into_iter()
        .map(|(name, mutant, expected)| (name, core.clone(), mutant, expected))
        .chain(
            core_mutants
                .into_iter()
                .map(|(name, mutant, expected)| (name, mutant, text.clone(), expected)),
        );
    for (name, mutant_core, mutant, expected) in every {
        assert!(
            mutant_core != core || mutant != text,
            "the mutation {name} changed nothing"
        );
        let found = problems(&mutant_core, &mutant);
        assert!(
            found.iter().any(|problem| problem.is(&expected)),
            "the spec test misses the mutation: {name}\nexpected {expected:?}\nfound {found:#?}"
        );
    }
}
