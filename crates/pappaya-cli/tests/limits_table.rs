use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::LazyLock;

use pappaya_check::check;
use pappaya_cli::commands::EXIT_REJECTED;
use pappaya_diag::Code;
use pappaya_english::{GCode, MOST_OPERATORS, MOST_READING_STEPS, MOST_READINGS};
use pappaya_interp::{
    BYTES_PER_STEP, Halt, MemoryHost, Stopped, Value, run_main, run_main_limited,
};
use pappaya_syntax::{MAX_NESTING, parse};
use regex::Regex;

const CORE_CHAPTER: &str = "spec/pappaya-v0.md";
const HEADING: &str = "## Limits\n";
const HEADER_ROW: &str = "| Limit | Boundary | Outcome | Modes | Today |";
const SEPARATOR_ROW: &str = "|---|---|---|---|---|";
const MODES: [&str; 6] = ["check", "run", "build", "native", "budgeted", "no-OS"];
const HALTED: &str = "`Stopped::Halt`";
const SPENT: &str = "`Stopped::OutOfSteps`";
const HOST_FAILED: &str = "host failure";
const ABORT_SIGNAL: &str = "abort signal";
const BYTE_SINK: &str = "byte sink";
const TYPED: [&str; 5] = [HALTED, SPENT, HOST_FAILED, ABORT_SIGNAL, BYTE_SINK];
const NO_LIMIT: &str = "no language limit";
const ENFORCED: &str = "enforced";
const LATER_PREFIX: &str = "not yet enforced: ";
const NO_MODE_YET: &str = "No mode gives it yet.";
const READER_ORDER: &str = "only the first of these is reported: ";
const NOT_THE_LANGUAGE: &str = "The step budget and its memory ceiling are not part of the language: no command and no binary exposes them";
const UNTIL_THEN: &str =
    "Until native resource checks are implemented, a native program whose thread is refused";
const BUILD_FOLLOWS: &str = "`build` reads a `.pap` file or a folder program through the same check as `check` and `run`, so an English limit holds under `build` exactly when its `check` and `run` row holds, and its `build` row names the same work.";
const BEFORE_RESERVED: &str = "`Stopped::OutOfSteps` before the buffer is reserved, for the operations and built-ins priced before they run";
const AFTER_THE_READ: &str = "`read_line`, `read_all` and `read_file` are billed by weight after the host has allocated their text, with no `isize::MAX` check on that weight";
const S3_LINE: &str = "**S3 Nesting.** Code may nest at most ";
const R17_LINE: &str = "A chain of calls deeper than ";
const POINTER: &str = "The Limits table gives this limit";

const BUDGET_SLACK_BYTES: u128 = 1 << 20;
const MIB: u128 = 1 << 20;
const EX_OSERR: u128 = 71;
const LARGEST_BUFFER_ON_64_BIT: u128 = 9_223_372_036_854_775_807;

const STRICT_NESTING: &str = "Nesting of strict code (S3)";
const ENGLISH_NESTING: &str = "Nesting of English, as the strict code it maps to (E3)";
const ENGLISH_READINGS: &str = "Readings of one stretch of an English sentence";
const ENGLISH_BRACKETS: &str = "Round brackets open at once in one English sentence";
const ENGLISH_OPERATORS: &str = "Binary operators in one English value";
const READING_WORK: &str = "Reading work for one English sentence";
const CALL_DEPTH: &str = "Call depth (R17)";
const ONE_BUFFER: &str = "One buffer of one value";
const REFUSED_ALLOCATION: &str = "Allocation the system refuses";
const REFUSED_THREAD: &str = "Thread refused at start";
const BUDGET_MEMORY: &str = "Memory of a budgeted run";
const BUDGET_STEPS: &str = "Steps of a budgeted run";
const NO_OS: &str = "No operating system";
const READER_LIMITS: [&str; 4] = [
    ENGLISH_NESTING,
    ENGLISH_BRACKETS,
    ENGLISH_OPERATORS,
    READING_WORK,
];

const INTERPRETER_WORK: &str = "interpreter allocation checks";
const RUNTIME_WORK: &str = "native resource checks";
const NO_OS_WORK: &str = "bare metal support";

const BUDGET_SOURCES: [&str; 3] = [
    "crates/pappaya-cli/src",
    "crates/pappaya-rt/src",
    "crates/pappaya-rust/src",
];
const BUDGET_NAMES: [&str; 3] = ["run_main_limited", "BYTES_PER_STEP", "Stopped"];
const NATIVE_SOURCES: [&str; 2] = ["crates/pappaya-rt/src", "crates/pappaya-rust/src"];
const ALLOCATION_HOOKS: [&str; 4] = [
    "global_allocator",
    "alloc_error_handler",
    "set_alloc_error_hook",
    "handle_alloc_error",
];

static GROUPED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d{1,3}(?:,\d{3})*$").expect("a pattern"));
static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`([PEGR]\d{4})`").expect("a pattern"));
static STATUS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"status (\d+)").expect("a pattern"));
static LATER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("^{LATER_PREFIX}({})$", *FOLLOW_UP)).expect("a pattern"));
static HOST_FAILURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"A \*\*host failure\*\*[^\n]*?exits with status (\d+)").expect("a pattern")
});
static FOLLOW_UP: LazyLock<String> = LazyLock::new(|| {
    [INTERPRETER_WORK, RUNTIME_WORK, NO_OS_WORK]
        .map(regex::escape)
        .join("|")
});
static WORK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"\b(?:{})\b", *FOLLOW_UP)).expect("a pattern"));
static REFUSED_STACK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"stack of (\d+) bytes").expect("a pattern"));

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(file: &str) -> String {
    fs::read_to_string(repo().join(file)).unwrap_or_else(|e| panic!("cannot read {file}: {e}"))
}

#[derive(Debug, Clone, PartialEq)]
enum Today {
    Enforced,
    Later(String),
}

fn later(work: &str) -> Today {
    Today::Later(work.to_string())
}

#[derive(Debug, Clone)]
struct Row {
    limit: String,
    boundary: String,
    outcome: String,
    modes: Vec<String>,
    today: Today,
}

impl Row {
    fn key(&self) -> (String, String) {
        (self.limit.clone(), self.modes.join(", "))
    }
}

struct Expected {
    limit: &'static str,
    modes: &'static str,
    numbers: Vec<u128>,
    codes: Vec<&'static str>,
    statuses: Vec<u128>,
    typed: Vec<&'static str>,
    today: Today,
    phrases: Vec<&'static str>,
}

impl Expected {
    fn key(&self) -> (String, String) {
        (self.limit.to_string(), self.modes.to_string())
    }

    fn saying(mut self, phrases: &[&'static str]) -> Expected {
        self.phrases = phrases.to_vec();
        self
    }
}

struct Facts {
    rows: Vec<Expected>,
    statuses_today: BTreeSet<u128>,
    nesting: u128,
    call_depth: u128,
    bytes_per_step: u128,
}

fn refused_thread() -> (ExitCode, u128, String) {
    let mut refusal = Vec::new();
    let status = pappaya_rt::run_with(
        |stack_bytes, _| Err(io::Error::other(format!("stack of {stack_bytes} bytes"))),
        pappaya_rt::Source {
            path: "main.papx",
            text: "",
            lines: &[],
            sentences: None,
        },
        &mut refusal,
        |_| pappaya_rt::EXIT_SUCCESS,
    );
    let refusal = String::from_utf8(refusal).expect("a UTF-8 refusal");
    let stack = REFUSED_STACK
        .captures(&refusal)
        .and_then(|found| found[1].parse().ok())
        .unwrap_or_else(|| panic!("the refusal does not carry the stack size: {refusal}"));
    (status, stack, refusal)
}

fn wide(number: usize) -> u128 {
    u128::try_from(number).expect("a usize fits in a u128")
}

fn facts() -> Facts {
    let nesting = wide(MAX_NESTING);
    let depth = wide(pappaya_interp::MAX_CALL_DEPTH);
    assert_eq!(
        pappaya_interp::MAX_CALL_DEPTH,
        pappaya_rt::MAX_CALL_DEPTH,
        "the interpreter and the native runtime must stop calls at one depth"
    );
    let abort = u128::from(pappaya_interp::EXIT_ABORT);
    assert_eq!(
        pappaya_interp::EXIT_ABORT,
        pappaya_rt::EXIT_ABORT,
        "the interpreter and the native runtime must give an abort one status"
    );
    let rejected = u128::from(EXIT_REJECTED);
    let readings = wide(MOST_READINGS);
    let operators = wide(MOST_OPERATORS);
    let steps = wide(MOST_READING_STEPS);
    let (_, stack, _) = refused_thread();
    let bytes_per_step = wide(BYTES_PER_STEP);
    let largest = LARGEST_BUFFER_ON_64_BIT;
    let row = |limit, modes, numbers, codes, statuses, typed, today| Expected {
        limit,
        modes,
        numbers,
        codes,
        statuses,
        typed,
        today,
        phrases: Vec::new(),
    };
    let rows = vec![
        row(
            STRICT_NESTING,
            "check, run, build",
            vec![nesting, nesting + 1],
            vec!["P0008"],
            vec![rejected],
            vec![],
            Today::Enforced,
        ),
        row(
            ENGLISH_NESTING,
            "check, run",
            vec![nesting, nesting + 1],
            vec!["P0008"],
            vec![rejected],
            vec![],
            Today::Enforced,
        ),
        row(
            ENGLISH_NESTING,
            "build",
            vec![nesting, nesting + 1],
            vec!["P0008"],
            vec![rejected],
            vec![],
            Today::Enforced,
        ),
        row(
            ENGLISH_READINGS,
            "check, run",
            vec![readings, readings + 1],
            vec!["G0002"],
            vec![rejected],
            vec![],
            Today::Enforced,
        ),
        row(
            ENGLISH_READINGS,
            "build",
            vec![readings],
            vec!["G0002"],
            vec![rejected],
            vec![],
            Today::Enforced,
        ),
        row(
            ENGLISH_BRACKETS,
            "check, run",
            vec![nesting, nesting + 1],
            vec!["P0008"],
            vec![rejected],
            vec![],
            Today::Enforced,
        ),
        row(
            ENGLISH_BRACKETS,
            "build",
            vec![nesting, nesting + 1],
            vec!["P0008"],
            vec![rejected],
            vec![],
            Today::Enforced,
        ),
        row(
            ENGLISH_OPERATORS,
            "check, run",
            vec![operators, operators + 1],
            vec!["G0010"],
            vec![rejected],
            vec![],
            Today::Enforced,
        ),
        row(
            ENGLISH_OPERATORS,
            "build",
            vec![operators, operators + 1],
            vec!["G0010"],
            vec![rejected],
            vec![],
            Today::Enforced,
        ),
        row(
            READING_WORK,
            "check, run",
            vec![steps],
            vec!["G0011"],
            vec![rejected],
            vec![],
            Today::Enforced,
        ),
        row(
            READING_WORK,
            "build",
            vec![steps],
            vec!["G0011"],
            vec![rejected],
            vec![],
            Today::Enforced,
        ),
        row(
            CALL_DEPTH,
            "run",
            vec![depth, depth + 1],
            vec!["R0004"],
            vec![abort],
            vec![],
            Today::Enforced,
        ),
        row(
            CALL_DEPTH,
            "native",
            vec![depth + 1, depth, depth],
            vec!["R0004"],
            vec![abort],
            vec![],
            Today::Enforced,
        ),
        row(
            CALL_DEPTH,
            "budgeted",
            vec![depth, depth + 1],
            vec!["R0004"],
            vec![],
            vec![HALTED],
            Today::Enforced,
        ),
        row(
            ONE_BUFFER,
            "run",
            vec![largest],
            vec![],
            vec![EX_OSERR],
            vec![HOST_FAILED],
            later(INTERPRETER_WORK),
        ),
        row(
            ONE_BUFFER,
            "native",
            vec![largest],
            vec![],
            vec![EX_OSERR],
            vec![HOST_FAILED],
            later(RUNTIME_WORK),
        ),
        row(
            ONE_BUFFER,
            "budgeted",
            vec![largest],
            vec![],
            vec![],
            vec![SPENT],
            Today::Enforced,
        )
        .saying(&[BEFORE_RESERVED, AFTER_THE_READ]),
        row(
            REFUSED_ALLOCATION,
            "run",
            vec![],
            vec![],
            vec![EX_OSERR],
            vec![HOST_FAILED],
            later(INTERPRETER_WORK),
        ),
        row(
            REFUSED_ALLOCATION,
            "budgeted",
            vec![],
            vec![],
            vec![],
            vec![HOST_FAILED],
            later(INTERPRETER_WORK),
        ),
        row(
            REFUSED_ALLOCATION,
            "native",
            vec![],
            vec![],
            vec![],
            vec![ABORT_SIGNAL],
            Today::Enforced,
        ),
        row(
            REFUSED_THREAD,
            "native",
            vec![stack / MIB],
            vec![],
            vec![EX_OSERR],
            vec![HOST_FAILED],
            later(RUNTIME_WORK),
        ),
        row(
            BUDGET_MEMORY,
            "budgeted",
            vec![bytes_per_step, BUDGET_SLACK_BYTES],
            vec![],
            vec![],
            vec![SPENT],
            later(INTERPRETER_WORK),
        ),
        row(
            BUDGET_STEPS,
            "budgeted",
            vec![u128::from(u64::MAX)],
            vec![],
            vec![],
            vec![SPENT],
            Today::Enforced,
        ),
        row(
            NO_OS,
            "no-OS",
            vec![depth],
            vec!["R0001", "R0005"],
            vec![],
            vec![BYTE_SINK],
            later(NO_OS_WORK),
        ),
    ];
    Facts {
        rows,
        statuses_today: BTreeSet::from([rejected, abort]),
        nesting,
        call_depth: depth,
        bytes_per_step,
    }
}

fn number(word: &str) -> Option<u128> {
    if !GROUPED.is_match(word) {
        return None;
    }
    word.replace(',', "").parse().ok()
}

fn numbers(cell: &str) -> Vec<u128> {
    cell.split_whitespace()
        .filter_map(|word| number(word.trim_matches(|c: char| "();.,:`".contains(c))))
        .collect()
}

fn codes(cell: &str) -> Vec<String> {
    CODE.captures_iter(cell)
        .map(|found| found[1].to_string())
        .collect()
}

fn statuses(cell: &str) -> Vec<u128> {
    STATUS
        .captures_iter(cell)
        .filter_map(|found| found[1].parse().ok())
        .collect()
}

fn typed(cell: &str) -> Vec<&'static str> {
    TYPED
        .iter()
        .copied()
        .filter(|word| cell.contains(word))
        .collect()
}

fn section(text: &str) -> Result<&str, String> {
    let start = match text.matches(HEADING).count() {
        0 => return Err("no `## Limits` section".to_string()),
        1 => text.find(HEADING).expect("found once") + HEADING.len(),
        _ => return Err("the `## Limits` section appears more than once".to_string()),
    };
    let rest = &text[start..];
    Ok(rest.find("\n## ").map_or(rest, |end| &rest[..end]))
}

fn cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

fn today(cell: &str) -> Result<Today, String> {
    if cell == ENFORCED {
        return Ok(Today::Enforced);
    }
    if let Some(found) = LATER.captures(cell) {
        return Ok(Today::Later(found[1].to_string()));
    }
    Err(format!(
        "Today is `{cell}`, neither `{ENFORCED}` nor `{LATER_PREFIX}named follow-up`"
    ))
}

fn rows(section: &str, problems: &mut Vec<String>) -> Vec<Row> {
    let lines: Vec<&str> = section
        .lines()
        .filter(|line| line.starts_with('|'))
        .collect();
    if lines.first() != Some(&HEADER_ROW) {
        problems.push(format!("the table's header is not `{HEADER_ROW}`"));
        return Vec::new();
    }
    if lines.get(1) != Some(&SEPARATOR_ROW) {
        problems.push("the table's header has no separator row under it".to_string());
    }
    let mut found: Vec<Row> = Vec::new();
    for line in lines.iter().skip(2) {
        let cell = cells(line);
        let [limit, boundary, outcome, modes, when] = cell.as_slice() else {
            problems.push(format!("a row without five cells: {line}"));
            continue;
        };
        let limit = if limit.is_empty() {
            match found.last() {
                Some(above) => above.limit.clone(),
                None => {
                    problems.push(format!("the first row has a blank Limit cell: {line}"));
                    continue;
                }
            }
        } else {
            limit.clone()
        };
        let today = today(when).unwrap_or_else(|why| {
            problems.push(format!("{limit}: {why}"));
            Today::Enforced
        });
        let modes = if modes.is_empty() {
            Vec::new()
        } else {
            modes.split(", ").map(str::to_string).collect()
        };
        found.push(Row {
            limit,
            boundary: boundary.clone(),
            outcome: outcome.clone(),
            modes,
            today,
        });
    }
    if found.is_empty() {
        problems.push("the table has no rows".to_string());
    }
    found
}

fn shape_problems(row: &Row, name: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if numbers(&row.boundary).is_empty() && !row.boundary.starts_with(NO_LIMIT) {
        problems.push(format!(
            "{name}: the boundary `{}` has no number and does not say `{NO_LIMIT}`",
            row.boundary
        ));
    }
    if codes(&row.outcome).is_empty()
        && statuses(&row.outcome).is_empty()
        && typed(&row.outcome).is_empty()
    {
        problems.push(format!(
            "{name}: the outcome `{}` names no code, no status and no result",
            row.outcome
        ));
    }
    if row.modes.is_empty() {
        problems.push(format!("{name}: no mode"));
    }
    for mode in &row.modes {
        if !MODES.contains(&mode.as_str()) {
            problems.push(format!("{name}: `{mode}` is not one of {MODES:?}"));
        }
    }
    problems
}

fn enforcement_problems(row: &Row, name: &str, facts: &Facts, host: Option<u128>) -> Vec<String> {
    let mut problems = Vec::new();
    let known: BTreeSet<&str> = Code::ALL
        .iter()
        .map(|code| code.id())
        .chain(GCode::ALL.iter().map(|code| code.id()))
        .collect();
    let host_failure = typed(&row.outcome).contains(&HOST_FAILED);
    if row.today == Today::Enforced {
        for code in codes(&row.outcome) {
            if !known.contains(code.as_str()) {
                problems.push(format!("{name}: enforced, but no code `{code}` exists"));
            }
        }
        for status in statuses(&row.outcome) {
            if !facts.statuses_today.contains(&status) {
                problems.push(format!(
                    "{name}: enforced, but no command exits with status {status} today"
                ));
            }
        }
        if host_failure {
            problems.push(format!(
                "{name}: enforced, but no mode gives a host failure yet"
            ));
        }
    }
    for status in statuses(&row.outcome) {
        if !facts.statuses_today.contains(&status) && Some(status) != host {
            problems.push(format!(
                "{name}: status {status} is no status the chapter gives"
            ));
        }
        if host_failure && Some(status) != host {
            problems.push(format!(
                "{name}: a host failure with status {status}, not the host-failure status"
            ));
        }
    }
    problems
}

fn expectation_problems(row: &Row, name: &str, wanted: &Expected) -> Vec<String> {
    let mut problems = Vec::new();
    let found_numbers = numbers(&row.boundary);
    if found_numbers != wanted.numbers {
        problems.push(format!(
            "{name}: the boundary gives {found_numbers:?}, the code {:?}",
            wanted.numbers
        ));
    }
    let found_codes = codes(&row.outcome);
    if found_codes != wanted.codes {
        problems.push(format!(
            "{name}: the outcome names {found_codes:?}, not {:?}",
            wanted.codes
        ));
    }
    let found_statuses = statuses(&row.outcome);
    if found_statuses != wanted.statuses {
        problems.push(format!(
            "{name}: the outcome gives status {found_statuses:?}, not {:?}",
            wanted.statuses
        ));
    }
    let found_typed = typed(&row.outcome);
    if found_typed != wanted.typed {
        problems.push(format!(
            "{name}: the outcome is {found_typed:?}, not {:?}",
            wanted.typed
        ));
    }
    for phrase in &wanted.phrases {
        if !row.outcome.contains(phrase) {
            problems.push(format!("{name}: the outcome no longer says `{phrase}`"));
        }
    }
    if row.today != wanted.today {
        problems.push(format!(
            "{name}: Today is {:?}, not {:?}",
            row.today, wanted.today
        ));
    }
    problems
}

fn row_problems(row: &Row, facts: &Facts, host: Option<u128>) -> Vec<String> {
    let name = format!("{} ({})", row.limit, row.modes.join(", "));
    let mut problems = shape_problems(row, &name);
    problems.extend(enforcement_problems(row, &name, facts, host));
    match facts.rows.iter().find(|wanted| wanted.key() == row.key()) {
        None => problems.push(format!("{name}: a row this test does not know")),
        Some(wanted) => problems.extend(expectation_problems(row, &name, wanted)),
    }
    problems
}

fn reader_order_problems(section: &str, rows: &[Row]) -> Vec<String> {
    let Some(line) = section.lines().find(|line| line.contains(READER_ORDER)) else {
        return vec!["the order of the reader limits is not stated".to_string()];
    };
    let stated = codes(line);
    let mut table: Vec<String> = Vec::new();
    for row in rows
        .iter()
        .filter(|row| READER_LIMITS.contains(&row.limit.as_str()))
    {
        for code in codes(&row.outcome) {
            if !table.contains(&code) {
                table.push(code);
            }
        }
    }
    if stated == table {
        Vec::new()
    } else {
        vec![format!(
            "the reader limits are ordered {stated:?}, but the table's reader rows give {table:?}"
        )]
    }
}

fn pointer_problems(text: &str, facts: &Facts) -> Vec<String> {
    let mut problems = Vec::new();
    for (start, limit) in [(S3_LINE, facts.nesting), (R17_LINE, facts.call_depth)] {
        match text.lines().find(|line| line.starts_with(start)) {
            None => problems.push(format!("no line starts with `{start}`")),
            Some(line) => {
                if !line.contains(POINTER) {
                    problems.push(format!("`{start}` does not point to the Limits table"));
                }
                if numbers(line).first() != Some(&limit) {
                    problems.push(format!("`{start}` does not give the limit {limit}"));
                }
            }
        }
    }
    problems
}

fn sentence_problems(section: &str, facts: &Facts) -> Vec<String> {
    let mut problems = Vec::new();
    if !section.contains(NO_MODE_YET) {
        problems.push(format!("the chapter does not say `{NO_MODE_YET}`"));
    }
    if !section.contains(NOT_THE_LANGUAGE) {
        problems.push(
            "the chapter does not say the step budget is not part of the language".to_string(),
        );
    }
    if !section.contains(&format!("times {} bytes", group(facts.bytes_per_step))) {
        problems.push(format!(
            "the budgeted memory does not price a step at {} bytes",
            facts.bytes_per_step
        ));
    }
    if !section.contains(BUILD_FOLLOWS) {
        problems
            .push("the chapter does not say when an English limit holds under `build`".to_string());
    }
    let today = [u128::from(pappaya_rt::EXIT_ABORT)];
    let expected_work = [RUNTIME_WORK];
    match section.lines().find(|line| line.contains(UNTIL_THEN)) {
        None => problems
            .push("the chapter does not say what happens until the later work lands".to_string()),
        Some(line) => {
            if statuses(line) != today {
                problems.push(format!(
                    "until the later work lands, the chapter gives statuses {:?}, not {today:?}",
                    statuses(line)
                ));
            }
            let named: Vec<&str> = WORK.find_iter(line).map(|found| found.as_str()).collect();
            if named != expected_work {
                problems.push(format!(
                    "until the later work lands, the chapter names {named:?}, not {expected_work:?}"
                ));
            }
        }
    }
    problems
}

fn problems(text: &str, facts: &Facts) -> Vec<String> {
    let mut problems = Vec::new();
    let section = match section(text) {
        Ok(section) => section,
        Err(why) => return vec![why],
    };
    let host = HOST_FAILURE
        .captures(section)
        .and_then(|found| found[1].parse::<u128>().ok());
    match host {
        None => problems.push("the host failure and its status are not stated".to_string()),
        Some(status) if status != EX_OSERR => problems.push(format!(
            "a host failure exits with status {status}, not {EX_OSERR} (EX_OSERR)"
        )),
        Some(_) => {}
    }
    let rows = rows(section, &mut problems);
    let mut keys = BTreeSet::new();
    for row in &rows {
        if !keys.insert(row.key()) {
            problems.push(format!("{:?} appears twice", row.key()));
        }
        problems.extend(row_problems(row, facts, host));
    }
    for wanted in &facts.rows {
        if !keys.contains(&wanted.key()) {
            problems.push(format!("no row for {} ({})", wanted.limit, wanted.modes));
        }
    }
    problems.extend(reader_order_problems(section, &rows));
    problems.extend(sentence_problems(section, facts));
    problems.extend(pointer_problems(text, facts));
    problems
}

fn group(number: u128) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

#[test]
fn the_core_chapter_states_every_limit_as_the_code_enforces_it() {
    let found = problems(&read(CORE_CHAPTER), &facts());
    assert!(found.is_empty(), "the Limits table:\n{}", found.join("\n"));
}

fn replaced_once(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "the chapter no longer holds `{from}`");
    text.replacen(from, to, 1)
}

#[test]
fn the_table_test_fails_when_a_row_is_incomplete_or_drifts() {
    let chapter = read(CORE_CHAPTER);
    let facts = facts();
    let first_row = format!("| {STRICT_NESTING} |");
    let mutations: [(&str, &str, &str); 27] = [
        ("the section deleted", HEADING, "## Bounds\n"),
        (
            "a number dropped",
            "| 100 levels accepted, 101 refused | `P0008` before",
            "| levels accepted, then refused | `P0008` before",
        ),
        ("an outcome emptied", "| `R0004`, status 2 |", "|  |"),
        (
            "the modes emptied",
            "| check, run, build | enforced |",
            "|  | enforced |",
        ),
        (
            "an unknown mode",
            "| budgeted | enforced |",
            "| tests | enforced |",
        ),
        (
            "the call depth drifted",
            "10,000 calls return, call 10,001 aborts;",
            "10,001 calls return, call 10,002 aborts;",
        ),
        (
            "a host failure claimed",
            "| native | not yet enforced: native resource checks |",
            "| native | enforced |",
        ),
        (
            "a later row without its follow-up",
            "| no-OS | not yet enforced: bare metal support |",
            "| no-OS | not yet enforced |",
        ),
        (
            "a later row naming the wrong follow-up",
            "| no-OS | not yet enforced: bare metal support |",
            "| no-OS | not yet enforced: interpreter allocation checks |",
        ),
        ("the first Limit cell blank", &first_row, "|  |"),
        (
            "a status drifted",
            "`P0008` before any run, status 3",
            "`P0008` before any run, status 4",
        ),
        (
            "the mapped English status changed to another real status",
            "`P0008` at the sentence (E15), status 3",
            "`P0008` at the sentence (E15), status 2",
        ),
        (
            "the budgeted call depth given another typed outcome",
            "`R0004`, returned to the calling test as `Stopped::Halt`",
            "`R0004`, returned to the calling test as `Stopped::OutOfSteps`",
        ),
        (
            "the reader order swapped",
            "then the operator count (`G0010`), then reading work (`G0011`)",
            "then reading work (`G0011`), then the operator count (`G0010`)",
        ),
        (
            "the budget made part of the language",
            "are not part of the language",
            "are part of the language",
        ),
        (
            "S3 no longer points to the table",
            "or it is `P0008`. The Limits table gives this limit",
            "or it is `P0008`. This limit",
        ),
        (
            "R17 no longer points to the table",
            "counts like any other. The Limits table gives this limit",
            "counts like any other. This limit",
        ),
        (
            "the step price drifted",
            "the step budget times 1,024 bytes",
            "the step budget times 2,048 bytes",
        ),
        (
            "the host-failure status drifted",
            "exits with status 71 (`EX_OSERR`)",
            "exits with status 70 (`EX_OSERR`)",
        ),
        (
            "a code that does not exist named",
            "| `G0010` at the sentence, status 3 | check, run | enforced |",
            "| `G0012` at the sentence, status 3 | check, run | enforced |",
        ),
        (
            "an enforced English reader row marked later again",
            "the bracket that goes over, status 3 | build | enforced |",
            "the bracket that goes over, status 3 | build | not yet enforced: interpreter allocation checks |",
        ),
        (
            "an English limit's build mode folded back into its check and run row",
            "| `G0011` at the sentence, status 3 | check, run | enforced |",
            "| `G0011` at the sentence, status 3 | check, run, build | enforced |",
        ),
        (
            "the budgeted check before reserving dropped",
            "`Stopped::OutOfSteps` before the buffer is reserved, for the operations and built-ins priced before they run; ",
            "`Stopped::OutOfSteps`; ",
        ),
        (
            "the host reads billed after allocation dropped",
            "; `read_line`, `read_all` and `read_file` are billed by weight after the host has allocated their text, with no `isize::MAX` check on that weight",
            "",
        ),
        (
            "the work named for today's native thread refusal swapped",
            "Until native resource checks are implemented, a native",
            "Until interpreter allocation checks are implemented, a native",
        ),
        (
            "the claim that build holds an English limit apart from check and run",
            "so an English limit holds under `build` exactly when its `check` and `run` row holds",
            "so an English limit holds under `build` whatever its `check` and `run` row says",
        ),
        (
            "today's refused-thread status drifted",
            "writes why to standard error and exits with status 2",
            "writes why to standard error and exits with status 3",
        ),
    ];
    let missed: Vec<&str> = mutations
        .iter()
        .filter(|(_, from, to)| problems(&replaced_once(&chapter, from, to), &facts).is_empty())
        .map(|(what, _, _)| *what)
        .collect();
    assert!(
        missed.is_empty(),
        "mutations the test did not catch: {missed:?}"
    );
}

fn calls(count: usize) -> String {
    format!(
        "function down(n: Int) -> Int {{ if n == 0 {{ return 0; }} return down(n - 1) + 1; }} function main() -> Int {{ return down({}); }}",
        count - 2
    )
}

fn too_deep(halt: &Halt) -> bool {
    matches!(halt, Halt::Abort(abort) if abort.code == Code::CallTooDeep)
}

#[test]
fn calls_stop_at_the_depth_the_table_gives_in_run_and_budgeted() {
    let depth = pappaya_interp::MAX_CALL_DEPTH;
    let checked = |source: &str| check(&parse(source).expect("parses")).expect("checks");
    let deepest = checked(&calls(depth));
    let over = checked(&calls(depth + 1));
    let returned = Ok(Value::Int(i64::try_from(depth - 2).expect("an Int")));
    assert_eq!(run_main(&deepest, &mut MemoryHost::default()), returned);
    assert!(matches!(run_main(&over, &mut MemoryHost::default()), Err(halt) if too_deep(&halt)));
    assert_eq!(
        run_main_limited(&deepest, &mut MemoryHost::default(), u64::MAX),
        returned.map_err(Stopped::Halt)
    );
    assert!(matches!(
        run_main_limited(&over, &mut MemoryHost::default(), u64::MAX),
        Err(Stopped::Halt(halt)) if too_deep(&halt)
    ));
}

#[test]
fn strict_brackets_stop_at_the_nesting_the_table_gives() {
    let nested = |brackets: usize| {
        format!(
            "function main() -> Int {{ return {}1{}; }}",
            "(".repeat(brackets),
            ")".repeat(brackets)
        )
    };
    assert!(parse(&nested(MAX_NESTING - 1)).is_ok());
    let refused = parse(&nested(MAX_NESTING)).expect_err("one bracket too many");
    assert_eq!(refused.code, Code::NestedTooDeeply);
}

#[test]
fn a_budgeted_run_stops_when_its_steps_are_spent() {
    let endless =
        check(&parse("function main() { while true { } }").expect("parses")).expect("checks");
    assert_eq!(
        run_main_limited(&endless, &mut MemoryHost::default(), 1_000),
        Err(Stopped::OutOfSteps)
    );
}

#[cfg(target_pointer_width = "64")]
#[test]
fn the_largest_buffer_the_table_names_is_isize_max_on_64_bit_targets() {
    assert_eq!(wide(isize::MAX.unsigned_abs()), LARGEST_BUFFER_ON_64_BIT);
}

#[test]
fn a_refused_native_thread_exits_with_the_status_the_chapter_gives_today() {
    let (status, stack, refusal) = refused_thread();
    assert_eq!(
        status,
        ExitCode::from(pappaya_rt::EXIT_ABORT),
        "a refused thread no longer exits with the abort status: update the Limits table"
    );
    assert!(
        refusal.contains(&format!("{} MiB", stack / MIB)),
        "the refusal does not name the stack: {refusal}"
    );
}

fn sources(root: &Path, found: &mut Vec<(PathBuf, String)>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(root)
        .unwrap_or_else(|e| panic!("cannot list {}: {e}", root.display()))
        .map(|entry| entry.expect("a folder entry").path())
        .collect();
    entries.sort();
    for entry in entries {
        if entry.is_dir() {
            sources(&entry, found);
        } else if entry.extension().is_some_and(|extension| extension == "rs") {
            let text = fs::read_to_string(&entry).expect("a Rust source");
            found.push((entry, text));
        }
    }
}

fn naming(folders: &[&str], names: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    for folder in folders {
        sources(&repo().join(folder), &mut found);
    }
    found
        .iter()
        .flat_map(|(file, text)| {
            names
                .iter()
                .filter(|name| text.contains(**name))
                .map(move |name| format!("{} names `{name}`", file.display()))
        })
        .collect()
}

#[test]
fn no_command_and_no_binary_exposes_the_step_budget() {
    let exposed = naming(&BUDGET_SOURCES, &BUDGET_NAMES);
    assert!(exposed.is_empty(), "{}", exposed.join("\n"));
    for command in [
        vec!["--help"],
        vec!["check", "--help"],
        vec!["run", "--help"],
        vec!["build", "--help"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_pappaya"))
            .args(&command)
            .env_remove("CLICOLOR_FORCE")
            .output()
            .expect("pappaya runs");
        let help = String::from_utf8_lossy(&output.stdout).to_lowercase();
        assert!(output.status.success(), "{command:?} failed");
        for word in ["budget", "step"] {
            assert!(
                !help.contains(word),
                "`pappaya {}` mentions `{word}`",
                command.join(" ")
            );
        }
    }
}

#[test]
fn a_native_program_leaves_a_refused_allocation_to_rusts_allocator() {
    let hooked = naming(&NATIVE_SOURCES, &ALLOCATION_HOOKS);
    assert!(hooked.is_empty(), "{}", hooked.join("\n"));
}
