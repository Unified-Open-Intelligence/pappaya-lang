mod command;
mod common;

use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use common::{Scratch, text};
use pappaya_rust::build::CACHE_VARIABLE;

const DEEPEST_ACCEPTED_FROM_MAIN: &str = "9998";
const ONE_DEEPER_FROM_MAIN: &str = "9999";
const ONE_SHORT_OF_THE_DEEPEST_FROM_MAIN: &str = "9997";
const RECURSION: &str = "function leaf(n: Int) -> Int {
    return n;
}

function down(n: Int) -> Int {
    if n == 0 {
        return BOTTOM;
    }
    return down(n - 1) + 1;
}

function main() -> Int {
    return MAIN;
}
";
const PROGRAM: &str = "program.papx";
const RAN: i32 = 0;
const ABORTED: i32 = 2;
const CALLS_TOO_DEEP: &str = "R0004";
const CALLS_TOO_DEEP_MESSAGE: &str = "calls are nested more than 10000 deep";

#[derive(Debug, PartialEq, Eq)]
struct Place {
    code: String,
    line: usize,
    col: usize,
}

fn shared_runtime_cache() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache")
}

fn built(folder: &Path) -> PathBuf {
    let binary = folder.join("program");
    let output = command::pappaya()
        .current_dir(folder)
        .env(CACHE_VARIABLE, shared_runtime_cache())
        .args(["build", PROGRAM, "-o"])
        .arg(&binary)
        .stdin(Stdio::null())
        .output()
        .expect("pappaya build starts");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    binary
}

fn run_and_built(bottom: &str, main: &str, status: i32) -> (String, [Output; 2]) {
    let scratch = Scratch::new();
    let program = RECURSION.replace("BOTTOM", bottom).replace("MAIN", main);
    scratch.file(PROGRAM, &program);
    let binary = built(scratch.dir());
    let run = command::pappaya()
        .current_dir(scratch.dir())
        .args(["run", PROGRAM])
        .stdin(Stdio::null())
        .output()
        .expect("pappaya run starts");
    let native = std::process::Command::new(&binary)
        .current_dir(scratch.dir())
        .stdin(Stdio::null())
        .output()
        .expect("the built program starts");
    for output in [&run, &native] {
        assert_eq!(
            output.status.code(),
            Some(status),
            "{}",
            text(&output.stderr)
        );
    }
    assert_eq!(text(&native.stdout), text(&run.stdout));
    assert_eq!(text(&native.stderr), text(&run.stderr));
    (program, [run, native])
}

fn printed(bottom: &str, main: &str) -> [String; 2] {
    let (_, outputs) = run_and_built(bottom, main, RAN);
    outputs.map(|output| {
        assert_eq!(text(&output.stderr), "");
        text(&output.stdout)
    })
}

fn number(part: &str) -> usize {
    part.parse()
        .unwrap_or_else(|_| panic!("{part:?} is not a number"))
}

fn strict_place(output: &Output) -> Place {
    let report = text(&output.stderr);
    let first = report.lines().next().expect("a report");
    assert!(first.ends_with(CALLS_TOO_DEEP_MESSAGE), "{first}");
    let rest = first
        .strip_prefix(&format!("{PROGRAM}:"))
        .unwrap_or_else(|| panic!("{first:?} does not start with {PROGRAM}:"));
    let (line, rest) = rest.split_once(':').expect("a line");
    let (col, rest) = rest.split_once(": ").expect("a column");
    Place {
        code: rest.split_whitespace().next().expect("a code").to_string(),
        line: number(line),
        col: number(col),
    }
}

fn place_of(program: &str, line_holding: &str, col_of: &str) -> Place {
    let (index, line) = program
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains(line_holding))
        .unwrap_or_else(|| panic!("no line holds {line_holding:?}"));
    Place {
        code: CALLS_TOO_DEEP.to_string(),
        line: index + 1,
        col: line.find(col_of).expect("the column's text") + 1,
    }
}

fn aborted_at(bottom: &str, main: &str, line_holding: &str, col_of: &str) {
    let (program, outputs) = run_and_built(bottom, main, ABORTED);
    let expected = place_of(&program, line_holding, col_of);
    for output in outputs {
        assert_eq!(text(&output.stdout), "");
        assert_eq!(strict_place(&output), expected);
    }
}

#[test]
fn the_deepest_accepted_recursion_runs_built_as_run() {
    assert_eq!(
        printed("0", &format!("down({DEEPEST_ACCEPTED_FROM_MAIN})")),
        ["9998\n", "9998\n"]
    );
}

#[test]
fn one_call_deeper_aborts_with_r0004_at_that_call_built_as_run() {
    aborted_at(
        "0",
        &format!("down({ONE_DEEPER_FROM_MAIN})"),
        "return down(n - 1) + 1;",
        "down(",
    );
}

#[test]
fn after_a_call_returns_a_sibling_call_at_the_same_depth_runs_built_as_run() {
    assert_eq!(
        printed(
            "leaf(1) + leaf(2) + leaf(3)",
            &format!(
                "down({ONE_SHORT_OF_THE_DEEPEST_FROM_MAIN}) + down({ONE_SHORT_OF_THE_DEEPEST_FROM_MAIN})"
            )
        ),
        ["20006\n", "20006\n"]
    );
}

#[test]
fn a_built_in_at_the_deepest_accepted_depth_runs_built_as_run() {
    assert_eq!(
        printed(
            "abs(-5)",
            &format!("down({ONE_SHORT_OF_THE_DEEPEST_FROM_MAIN})")
        ),
        ["10002\n", "10002\n"]
    );
}

#[test]
fn a_built_in_one_call_deeper_aborts_with_r0004_at_the_built_in_built_as_run() {
    aborted_at(
        "abs(-5)",
        &format!("down({DEEPEST_ACCEPTED_FROM_MAIN})"),
        "return abs(-5);",
        "abs(",
    );
}
