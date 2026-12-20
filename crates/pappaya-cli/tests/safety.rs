mod command;
mod common;
mod programs;
mod root;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::{Child, Output, Stdio};
use std::time::{Duration, Instant};

use common::{Scratch, text};
use pappaya_check::check;
use pappaya_interp::{
    EXIT_ABORT, EXIT_ERR, EXIT_SUCCESS, Halt, MemoryHost, Stopped, Value, run_main_limited,
};
use pappaya_syntax::parse;
use programs::programs_in;
use regex::Regex;
use root::repo_root;

const HEADING: &str = "## What a checked program does";
const R19_HEADING: &str = "**R19 ";
const BUILT_INS: &str = "## Built-in functions";
const CORE_CHAPTER: &str = "spec/pappaya-v0.md";
const FOREVER: Duration = Duration::from_secs(1);
const BUDGET: u64 = 1_000_000;

const RETURNS: &str = r"(?:: |; )it returns from `main` and finishes as R19 says, with status (\d+), or status (\d+) for an `Err`; ";
const ABORTS: &str = r"; it aborts with a run-time code, `(R\d{4})` to `(R\d{4})`, and status (\d+), where the call-depth limit is `(R\d{4})`";
const RUNS_FOREVER: &str = r"; or it runs forever, since `pappaya run` has no step limit\.";
const BUDGETED: &str = r"it ends whenever every host call it makes returns: it gives its caller `main`'s value, `Stopped::(\w+)` with the abort, or `Stopped::(\w+)` when its steps are spent";
const HOST_FAILURE: &str =
    r"a host failure exits with status (\d+), never with an `R` code, and no mode gives it yet; ";
const REFUSED: &str = r"an allocation the system refuses is, under `run`, a host failure for the reservations a program's values make while any other allocation ends the process as in native, (enforced|not yet enforced), in the budgeted mode a host failure returned to the calling test, (enforced|not yet enforced), and in a native program an end by Rust's allocator with its abort signal and no status from the host, (enforced|not yet enforced)\.";
const CITES: &str = "The Limits table gives the endings the system decides, and this section claims only what it says today: ";
const LIMITS: &str = "## Limits";
const REFUSED_ALLOCATION: &str = "Allocation the system refuses";
const RESERVATIONS: &str = "for the reservations a program's values make";
const OTHER_ALLOCATION: &str = "any other allocation ends the process as in native";
const ENFORCED: &str = "enforced";
const TABLE_HOST_FAILURE: &str = "A **host failure** ";
const NEVER_AN_R_CODE: &str = "It is never an `R` code";
const NO_MODE_YET: &str = "No mode gives it yet.";
const STATED: [&str; 4] = [
    "has three outcomes in the language: ",
    "the host can still keep a run waiting inside a host call",
    "It never meets a value of the wrong type",
    "so a handle never leaves the calls made from `main`",
];

fn chapter() -> String {
    fs::read_to_string(repo_root().join(CORE_CHAPTER)).expect("the core chapter")
}

fn at(text: &str, marker: &str) -> Option<usize> {
    if text.starts_with(marker) {
        return Some(0);
    }
    text.find(&format!("\n{marker}")).map(|found| found + 1)
}

fn paragraph(text: &str) -> Result<&str, String> {
    let start =
        at(text, &format!("{HEADING}\n")).ok_or_else(|| format!("no `{HEADING}` section"))?;
    if text.matches(&format!("{HEADING}\n")).count() != 1 {
        return Err("the section appears more than once".to_string());
    }
    let rule = at(text, R19_HEADING).ok_or("no R19")?;
    let built_ins = at(text, BUILT_INS).ok_or("no built-in functions")?;
    if rule > start || start > built_ins {
        return Err("the section must come straight after R19".to_string());
    }
    let between = &text[rule..start];
    if between.contains("\n## ") || between.contains("\n**R") || between.contains("\n**S") {
        return Err("the section must come straight after R19".to_string());
    }
    let body = text[start + HEADING.len()..built_ins].trim();
    if body.is_empty() || body.contains('\n') {
        return Err(format!("the section must hold one paragraph:\n{body}"));
    }
    Ok(body)
}

fn rule_19(text: &str) -> &str {
    let start = at(text, R19_HEADING).unwrap_or(text.len());
    let rest = &text[start..];
    &rest[..at(rest, "## ").unwrap_or(rest.len())]
}

fn status_after(text: &str, opening: &str) -> Option<u8> {
    let line = text.lines().find(|line| line.starts_with(opening))?;
    let found = Regex::new(r"status (\d+)").ok()?.captures(line)?;
    found[1].parse().ok()
}

fn table(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            match cells.as_slice() {
                ["", code, rule, _, ""] if code.len() == 5 && code.starts_with('R') => {
                    Some((code.to_string(), rule.to_string()))
                }
                _ => None,
            }
        })
        .collect()
}

struct Limit {
    limit: String,
    outcome: String,
    modes: Vec<String>,
    today: String,
}

fn limits_section(text: &str) -> &str {
    let Some(start) = at(text, &format!("{LIMITS}\n")) else {
        return "";
    };
    let rest = &text[start + LIMITS.len()..];
    &rest[..rest.find("\n## ").unwrap_or(rest.len())]
}

fn limit_rows(section: &str) -> Vec<Limit> {
    let mut rows: Vec<Limit> = Vec::new();
    for line in section.lines().filter(|line| line.starts_with('|')) {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let ["", limit, _, outcome, modes, today, ""] = cells.as_slice() else {
            continue;
        };
        if *limit == "Limit" || limit.starts_with("---") {
            continue;
        }
        let limit = match (limit.is_empty(), rows.last()) {
            (true, Some(above)) => above.limit.clone(),
            _ => limit.to_string(),
        };
        rows.push(Limit {
            limit,
            outcome: outcome.to_string(),
            modes: modes.split(", ").map(str::to_string).collect(),
            today: today.to_string(),
        });
    }
    rows
}

fn row<'r>(rows: &'r [Limit], limit: &str, mode: &str) -> Option<&'r Limit> {
    rows.iter()
        .find(|row| row.limit == limit && row.modes.iter().any(|named| named == mode))
}

fn cited_problems(text: &str, words: &str) -> Vec<String> {
    let mut found = Vec::new();
    let section = limits_section(text);
    let rows = limit_rows(section);
    if !words.contains(CITES) {
        found.push("the paragraph must cite the Limits table".to_string());
    }
    let table_line = section
        .lines()
        .find(|line| line.starts_with(TABLE_HOST_FAILURE))
        .unwrap_or_default();
    let table_status: Option<u8> =
        captured(r"exits with status (\d+)", table_line).and_then(|parts| parts[0].parse().ok());
    match captured(HOST_FAILURE, words) {
        Some(parts) => {
            let stated: Option<u8> = parts[0].parse().ok();
            if stated.is_none() || stated != table_status {
                found.push(format!(
                    "a host failure exits with status {stated:?}; the Limits table says {table_status:?}"
                ));
            }
            if !table_line.contains(NEVER_AN_R_CODE) {
                found.push(
                    "the Limits table no longer says a host failure is never an `R` code"
                        .to_string(),
                );
            }
            let given: Vec<String> = rows
                .iter()
                .filter(|row| row.outcome.starts_with("host failure") && row.today == ENFORCED)
                .map(|row| format!("{} ({})", row.limit, row.modes.join(", ")))
                .collect();
            if !table_line.contains(NO_MODE_YET) || !given.is_empty() {
                found.push(format!(
                    "the paragraph says no mode gives a host failure yet; the Limits table enforces {given:?}"
                ));
            }
        }
        None => found.push("the paragraph must state the host failure".to_string()),
    }
    match captured(REFUSED, words) {
        Some(parts) => {
            let expected: [(&str, &str, &[&str]); 3] = [
                ("run", "host failure", &[RESERVATIONS, OTHER_ALLOCATION]),
                (
                    "budgeted",
                    "host failure, returned to the calling test",
                    &[],
                ),
                ("native", "Rust's allocator", &[]),
            ];
            for ((mode, outcome, halves), stated) in expected.into_iter().zip(&parts) {
                match row(&rows, REFUSED_ALLOCATION, mode) {
                    None => found.push(format!(
                        "the Limits table has no refused allocation for {mode}"
                    )),
                    Some(limit) => {
                        if !limit.outcome.starts_with(outcome)
                            || halves.iter().any(|half| !limit.outcome.contains(half))
                        {
                            found.push(format!(
                                "a refused allocation under {mode} is {:?} in the Limits table",
                                limit.outcome
                            ));
                        }
                        let enforced = limit.today == ENFORCED;
                        if enforced != (stated == ENFORCED) {
                            found.push(format!(
                                "the paragraph says a refused allocation under {mode} is {stated}; the Limits table says {:?}",
                                limit.today
                            ));
                        }
                    }
                }
            }
            if !row(&rows, REFUSED_ALLOCATION, "native").is_some_and(|limit| {
                limit.outcome.contains("abort signal")
                    && limit.outcome.contains("no status from the host")
            }) {
                found.push("the Limits table no longer ends a native program with the abort signal and no status".to_string());
            }
        }
        None => found.push("the paragraph must state the refused allocation".to_string()),
    }
    found
}

fn captured(pattern: &str, text: &str) -> Option<Vec<String>> {
    let found = Regex::new(pattern).ok()?.captures(text)?;
    Some(
        found
            .iter()
            .skip(1)
            .map(|part| part.map_or(String::new(), |part| part.as_str().to_string()))
            .collect(),
    )
}

fn number(code: &str) -> u16 {
    code[1..]
        .parse()
        .unwrap_or_else(|error| panic!("`{code}` is not a run-time code: {error}"))
}

fn variant(stopped: &Stopped) -> String {
    format!("{stopped:?}")
        .split('(')
        .next()
        .unwrap_or_default()
        .to_string()
}

fn problems(text: &str) -> Vec<String> {
    let words = match paragraph(text) {
        Ok(words) => words,
        Err(problem) => return vec![problem],
    };
    let mut found = Vec::new();
    for phrase in STATED {
        if !words.contains(phrase) {
            found.push(format!("the paragraph must say {phrase:?}"));
        }
    }
    let r19 = rule_19(text);
    let r19_ok = status_after(r19, "- Unit and `Ok`");
    let r19_err = status_after(r19, "- `Err(e)`");
    let r19_abort = status_after(r19, "- An abort");
    match captured(RETURNS, words) {
        Some(parts) => {
            let ok = parts[0].parse().ok();
            let err = parts[1].parse().ok();
            if ok != r19_ok || ok != Some(EXIT_SUCCESS) {
                found.push(format!(
                    "a return gives status {ok:?}; R19 says {r19_ok:?}, the interpreter {EXIT_SUCCESS}"
                ));
            }
            if err != r19_err || err != Some(EXIT_ERR) {
                found.push(format!(
                    "an `Err` gives status {err:?}; R19 says {r19_err:?}, the interpreter {EXIT_ERR}"
                ));
            }
        }
        None => found.push("the paragraph must state the return outcome".to_string()),
    }
    match captured(ABORTS, words) {
        Some(parts) => {
            let named: BTreeSet<String> = (number(&parts[0])..=number(&parts[1]))
                .map(|n| format!("R{n:04}"))
                .collect();
            let codes = table(text);
            if named != codes.keys().cloned().collect() {
                found.push(format!(
                    "the paragraph names {named:?}; the code table has {:?}",
                    codes.keys()
                ));
            }
            let abort = parts[2].parse().ok();
            if abort != r19_abort || abort != Some(EXIT_ABORT) {
                found.push(format!(
                    "an abort gives status {abort:?}; R19 says {r19_abort:?}, the interpreter {EXIT_ABORT}"
                ));
            }
            let depth = text
                .lines()
                .find(|line| line.starts_with(&format!("| {} |", parts[3])));
            if !depth.is_some_and(|line| line.contains("call depth")) {
                found.push(format!("{} is not the call-depth limit", parts[3]));
            }
        }
        None => found.push("the paragraph must state the abort outcome".to_string()),
    }
    if captured(RUNS_FOREVER, words).is_none() {
        found.push("the paragraph must say a run can go on forever".to_string());
    }
    let statuses = Regex::new(r"status \d+").map_or(0, |pattern| pattern.find_iter(words).count());
    if statuses != 4 {
        found.push(format!("the paragraph names {statuses} statuses, not 4"));
    }
    found.extend(cited_problems(text, words));
    match captured(BUDGETED, words) {
        Some(parts) => {
            let halt = variant(&Stopped::Halt(Halt::Malformed(String::new())));
            let spent = variant(&Stopped::OutOfSteps);
            if parts[0] != halt || parts[1] != spent {
                found.push(format!(
                    "the budgeted mode returns `{halt}` for an abort and `{spent}` for spent steps, not `{}` and `{}`",
                    parts[0], parts[1]
                ));
            }
        }
        None => found.push("the paragraph must state the budgeted mode's results".to_string()),
    }
    let paths = Regex::new(r"`([a-z_-]+(?:/[A-Za-z0-9_.-]+)+)`").map_or(Vec::new(), |pattern| {
        pattern
            .captures_iter(words)
            .map(|path| path[1].to_string())
            .collect()
    });
    if paths.is_empty() {
        found.push("the paragraph must name its tests".to_string());
    }
    for path in paths {
        if !repo_root().join(&path).exists() {
            found.push(format!("{path} does not exist"));
        }
    }
    found
}

fn swapped(text: &str, one: &str, other: &str) -> String {
    text.split(one)
        .map(|part| part.replace(other, one))
        .collect::<Vec<_>>()
        .join(other)
}

fn within(text: &str, region: &str, change: impl Fn(&str) -> String) -> String {
    text.replacen(region, &change(region), 1)
}

#[test]
fn the_core_chapter_states_how_a_checked_program_ends() {
    let found = problems(&chapter());
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn the_spec_test_fails_when_the_paragraph_goes_or_drifts() {
    let text = chapter();
    let words = paragraph(&text).expect("the paragraph").to_string();
    let r19 = rule_19(&text).to_string();
    let limits = limits_section(&text).to_string();
    let section = format!("{HEADING}\n\n{words}\n\n");
    let moved =
        text.replacen(&section, "", 1)
            .replacen(R19_HEADING, &format!("{section}{R19_HEADING}"), 1);
    let mutants = [
        ("deleted", text.replacen(&section, "", 1)),
        ("moved before R19", moved),
        (
            "split in two",
            within(&text, &words, |p| p.replacen(". ", ".\n\n", 1)),
        ),
        (
            "forever negated",
            within(&text, &words, |p| {
                p.replace("or it runs forever", "or it never runs forever")
            }),
        ),
        (
            "wrong type negated",
            within(&text, &words, |p| {
                p.replace("It never meets", "It sometimes meets")
            }),
        ),
        (
            "return and abort statuses swapped",
            within(&text, &words, |p| swapped(p, "status 0", "status 2")),
        ),
        (
            "R19's success and Err statuses swapped",
            within(&text, &r19, |p| swapped(p, "status 0", "status 1")),
        ),
        (
            "R19's success and abort statuses swapped",
            within(&text, &r19, |p| swapped(p, "status 0", "status 2")),
        ),
        (
            "budgeted variants swapped",
            within(&text, &words, |p| {
                swapped(p, "`Stopped::Halt`", "`Stopped::OutOfSteps`")
            }),
        ),
        (
            "code range narrowed",
            within(&text, &words, |p| {
                p.replace("`R0005`, and status", "`R0004`, and status")
            }),
        ),
        (
            "call-depth code changed",
            within(&text, &words, |p| {
                p.replace("limit is `R0004`", "limit is `R0003`")
            }),
        ),
        (
            "the citation of the Limits table dropped",
            within(&text, &words, |p| {
                p.replace("The Limits table gives", "This section gives")
            }),
        ),
        (
            "the paragraph's host-failure status drifted",
            within(&text, &words, |p| {
                p.replace("exits with status 71", "exits with status 70")
            }),
        ),
        (
            "the table's host-failure status drifted",
            within(&text, &limits, |p| {
                p.replace("exits with status 71", "exits with status 70")
            }),
        ),
        (
            "the paragraph claims a refused allocation under run is enforced",
            within(&text, &words, |p| {
                p.replace(
                    "ends the process as in native, not yet enforced",
                    "ends the process as in native, enforced",
                )
            }),
        ),
        (
            "the paragraph drops the allocation under run that is not a host failure",
            within(&text, &words, |p| {
                p.replace(
                    " while any other allocation ends the process as in native",
                    "",
                )
            }),
        ),
        (
            "the paragraph claims the budgeted reservation refusal is enforced",
            within(&text, &words, |p| {
                p.replace(
                    "returned to the calling test, not yet enforced",
                    "returned to the calling test, enforced",
                )
            }),
        ),
        (
            "the table enforces a host failure the paragraph says no mode gives",
            within(&text, &limits, |p| {
                p.replace(
                    "ends the process as in native | run | not yet enforced: interpreter allocation checks |",
                    "ends the process as in native | run | enforced |",
                )
            }),
        ),
        (
            "the table stops enforcing the native allocator's abort",
            within(&text, &limits, |p| {
                p.replace(
                    "no status from the host | native | enforced |",
                    "no status from the host | native | not yet enforced: native resource checks |",
                )
            }),
        ),
        (
            "host condition dropped",
            within(&text, &words, |p| {
                p.replace(" whenever every host call it makes returns", "")
            }),
        ),
    ];
    for (name, mutant) in mutants {
        assert_ne!(mutant, text, "the mutation {name} changed nothing");
        assert!(
            !problems(&mutant).is_empty(),
            "the spec test misses the mutation: {name}"
        );
    }
}

fn file(scratch: &Scratch, name: &str, source: &str) -> String {
    scratch.file(name, source).display().to_string()
}

fn run(program: &str, stdout: Stdio) -> Output {
    command::pappaya()
        .args(["run", program])
        .stdin(Stdio::null())
        .stdout(stdout)
        .output()
        .expect("pappaya runs")
}

fn ran(scratch: &Scratch, name: &str, source: &str) -> Output {
    run(&file(scratch, name, source), Stdio::piped())
}

fn reported_code(program: &str, stderr: &[u8]) -> (String, String) {
    let report = text(stderr);
    let heading = report.lines().next().unwrap_or_default();
    let named = Path::new(program)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(program);
    let rest = heading
        .strip_prefix(named)
        .unwrap_or_else(|| panic!("the report is not headed by the program: {report}"));
    let found = Regex::new(r"^:\d+:\d+: (R\d{4}) \((R\d+)\) ")
        .expect("a pattern")
        .captures(rest)
        .unwrap_or_else(|| panic!("the heading has no run-time code field: {heading}"));
    (found[1].to_string(), found[2].to_string())
}

#[test]
fn a_return_from_main_finishes_with_status_0_or_1() {
    let scratch = Scratch::new();
    let finished = ran(&scratch, "first.papx", "function main() {}\n");
    assert_eq!(finished.status.code(), Some(i32::from(EXIT_SUCCESS)));
    let value = ran(
        &scratch,
        "second.papx",
        "function main() -> Int { return 7; }\n",
    );
    assert_eq!(value.status.code(), Some(i32::from(EXIT_SUCCESS)));
    assert_eq!(text(&value.stdout), "7\n");
    let failed = ran(
        &scratch,
        "third.papx",
        "function main() -> Result[Int, String] { return Err(\"no\"); }\n",
    );
    assert_eq!(failed.status.code(), Some(i32::from(EXIT_ERR)));
    assert_eq!(text(&failed.stderr), "error: no\n");
}

const ABORTING: [(&str, &str); 4] = [
    (
        "R0001",
        "function main() -> Int { let x = 9223372036854775807; return x + 1; }\n",
    ),
    (
        "R0002",
        "function main() -> Int { let xs = [1]; return xs[1]; }\n",
    ),
    (
        "R0003",
        "function main() -> Int { let z = 0; return 1 / z; }\n",
    ),
    (
        "R0004",
        "function down(n: Int) -> Int { return down(n + 1); }\nfunction main() -> Int { return down(0); }\n",
    ),
];

#[test]
fn each_abort_reports_its_code_and_exits_with_status_2() {
    let scratch = Scratch::new();
    let rules = table(&chapter());
    for (index, (code, source)) in ABORTING.into_iter().enumerate() {
        let program = file(&scratch, &format!("program-{index}.papx"), source);
        let out = run(&program, Stdio::piped());
        assert_eq!(out.status.code(), Some(i32::from(EXIT_ABORT)), "{code}");
        assert_eq!(
            reported_code(&program, &out.stderr),
            (code.to_string(), rules[code].clone())
        );
        assert!(out.stdout.is_empty(), "{code}");
    }
}

#[cfg(unix)]
#[test]
fn output_that_cannot_be_written_is_r0005_and_status_2() {
    let scratch = Scratch::new();
    let program = file(
        &scratch,
        "program.papx",
        "function main(out: Stdout) { print(out, \"hi\"); }\n",
    );
    let read_only = fs::File::open(scratch.file("read-only.txt", "")).expect("a read-only file");
    let out = run(&program, Stdio::from(read_only));
    assert_eq!(out.status.code(), Some(i32::from(EXIT_ABORT)));
    let rules = table(&chapter());
    assert_eq!(
        reported_code(&program, &out.stderr),
        ("R0005".to_string(), rules["R0005"].clone())
    );
}

fn stop(mut child: Child) {
    child.kill().expect("the run can be stopped");
    child.wait().expect("the run is reaped");
}

#[test]
fn pappaya_run_has_no_step_limit_so_a_loop_runs_until_it_is_stopped() {
    let scratch = Scratch::new();
    let program = file(
        &scratch,
        "program.papx",
        "function main() { while true { } }\n",
    );
    let mut child = command::pappaya()
        .args(["run", &program])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("pappaya starts");
    let started = Instant::now();
    while started.elapsed() < FOREVER {
        if let Some(status) = child.try_wait().expect("the run can be polled") {
            panic!("an endless loop ended with {status}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    stop(child);
}

fn limited(source: &str, steps: u64) -> Result<Value, Stopped> {
    let program = check(&parse(source).expect("parses")).expect("checks");
    run_main_limited(&program, &mut MemoryHost::default(), steps)
}

fn aborted_with(outcome: Result<Value, Stopped>) -> String {
    match outcome {
        Err(Stopped::Halt(Halt::Abort(abort))) => abort.code.id().to_string(),
        other => panic!("an abort comes back as `Stopped::Halt`, not {other:?}"),
    }
}

#[test]
fn the_budgeted_mode_returns_every_ending_to_its_caller() {
    assert_eq!(
        limited("function main() -> Int { return 7; }", BUDGET),
        Ok(Value::Int(7))
    );
    assert_eq!(
        aborted_with(limited(
            "function main() -> Int { let z = 0; return 1 / z; }",
            BUDGET
        )),
        "R0003"
    );
    assert_eq!(
        limited("function main() { while true { } }", BUDGET),
        Err(Stopped::OutOfSteps)
    );
    let too_large = "function main() -> Int { var s = \"x\"; var i = 0; while i < 16 { s = s + s; i = i + 1; } let parts = split(s, \"\"); let big = join(parts, s); return len(big); }";
    assert_eq!(limited(too_large, 100_000), Err(Stopped::OutOfSteps));
    assert_eq!(
        aborted_with(limited(
            "function down(n: Int) -> Int { return down(n + 1); }\nfunction main() -> Int { return down(0); }",
            BUDGET,
        )),
        "R0004"
    );
}

const REFUSED_KINDS: [&str; 2] = ["error", "fix"];
const ACCEPTED_KINDS: [&str; 3] = ["value", "exit", "abort"];

fn expected_kind(program: &Path) -> String {
    let expect = fs::read_to_string(program.with_extension("expect"))
        .unwrap_or_else(|error| panic!("{}: {error}", program.display()));
    expect
        .lines()
        .find_map(|line| line.strip_prefix("expect: "))
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or_else(|| panic!("{} has no `expect:` line", program.display()))
        .to_string()
}

#[test]
fn no_checked_program_in_the_conformance_suite_meets_a_value_of_the_wrong_type() {
    let programs = programs_in("conformance", "papx");
    let mut runs = 0;
    let mut refusals = 0;
    for program in &programs {
        let source = fs::read_to_string(program).expect("a program");
        let checked = parse(&source).ok().and_then(|tree| check(&tree).ok());
        let kind = expected_kind(program);
        match checked {
            None => {
                assert!(
                    REFUSED_KINDS.contains(&kind.as_str()),
                    "{} expects `{kind}` but does not check",
                    program.display()
                );
                refusals += 1;
            }
            Some(checked) => {
                assert!(
                    ACCEPTED_KINDS.contains(&kind.as_str()),
                    "{} expects `{kind}` but checks",
                    program.display()
                );
                let outcome = run_main_limited(&checked, &mut MemoryHost::default(), BUDGET);
                if let Err(Stopped::Halt(Halt::Malformed(problem))) = outcome {
                    panic!(
                        "{} met a value of the wrong type: {problem}",
                        program.display()
                    );
                }
                runs += 1;
            }
        }
    }
    assert_eq!(runs + refusals, programs.len());
    assert!(runs >= 100, "only {runs} checked programs ran");
}
