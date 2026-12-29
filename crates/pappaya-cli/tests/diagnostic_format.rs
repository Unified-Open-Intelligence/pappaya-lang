mod bounded;
mod command;
mod common;
mod legacy_json;
mod refused_programs;
mod root;
mod schema;
mod spec_part;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::{Scratch, text};

use legacy_json::{ENGLISH_TWICE_JSON, STRICT_JSON};
use pappaya_cli::commands::{EXIT_REJECTED, EXIT_SUCCESS, EXIT_UNREADABLE, EXIT_USAGE};
use pappaya_cli::internal_error::EXIT_INTERNAL_ERROR;
use pappaya_cli::output::EXIT_UNREPORTED;
use pappaya_interp::EXIT_ABORT;
use pappaya_rust::build::{BuildError, Named};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use refused_programs::{ENGLISH_TWICE, STRICT_PROGRAM};
use root::repo_root;
use schema::{DRAFT, Fault, Problem, Schema, Unreadable, Why};
use serde_json::{Value, json};
use spec_part::{
    Placement, cell, command_names, help, part, read, rendered, rows, said_in, sections,
};

const FORMAT: &str = "spec/diagnostics-v1.md";
const SCHEMA: &str = "spec/diagnostics-v1.schema.json";
const EXAMPLES: &str = "spec/diagnostics-v1.examples.jsonl";
const CORE_CHAPTER: &str = "spec/pappaya-v0.md";
const ENGLISH_CHAPTER: &str = "spec/english-v0.md";
const SPEC_README: &str = "spec/README.md";
const FORMAT_NAME: &str = "diagnostics-v1.md";

const R16_SHOWN: &str = "R16 Diagnostics. `pappaya check --json` reports problems as JSON; `spec/diagnostics-v1.md` gives that document and the versioned format.";
const E15_1_STARTS: &str = "A refusal gives its code, its rule as the code tables give it";
const E15_1_ENDS: &str = "`check --json` and the versioned format (`spec/diagnostics-v1.md`) keep every field's characters as they are.";

const END_LINE_PART: &str = "The end line";
const BEFORE_END_LINE: &str = "The program's standard error";
const AFTER_END_LINE: &str = "Writing";
const END_LINE_COLUMNS: [&str; 3] = ["Exit", "Status", "What Pappaya writes"];
const HOST_FAILURE_STATUS: u8 = 71;
const NATIVE_PANIC_STATUS: u8 = 1;
const END_LINE_SAYS: [&str; 8] = [
    "The last line is the end line, `{\"version\":1,\"end\":true,\"count\":N,\"stopped\":S}`, holding these four fields and no other.",
    "N is the number of diagnostic objects before it; output records are not counted.",
    "S is `true` when E15.3's cap stopped the reading at the 50th refusal, and `false` otherwise.",
    "Every exit Pappaya controls writes the end line, a command's and a native binary's alike, one case at a time:",
    "Under `run`, a list or a text that does not fit in one allocation is the Limits table's row \"Allocation the system refuses\": it is the malformed-halt row above until that mode exists (interpreter allocation checks), and the host row once the mode gives it.",
    "A length that does not fit in an `Int`, and a program the checker did not accept, stay on the malformed-halt row.",
    "So a stream whose last line is not an end line was cut short.",
    "The format changes no exit status, except as Writing and the part on the program's standard error say.",
];

const WRITING_PART: &str = "Writing";
const WRITING_SAYS: &str = "A diagnostic object or the end line that Pappaya cannot write makes the exit status 74. The only exception is `pappaya run` once it holds the status of the program it ran: that status stands, as R19's table lets an abort's status stand when its report cannot be written. A native binary has no such exception. An output record that cannot be written is the program's own write failing, which the part on the program's standard error gives.";

const OUTPUT_PART: &str = "The program's standard error";
const OUTPUT_SAYS: [&str; 4] = [
    "is carried in output records, `{\"version\":1,\"output\":T}`: one for each `Stderr` write and one for the `error:` line, each written as that write happens, in the order written, T the text of that write.",
    "Joined in order, the texts of the output records are exactly what the run writes to standard error without the format, a last write with no line end included: nothing is added, dropped or moved.",
    "So no text of the program's is ever a line of the stream: a line it writes that reads like an end line, or like a diagnostic object, is inside T, and a write with no line end still ends its record.",
    "An output record is the program's own write: one that cannot be written, the `error:` line's included, aborts the run with `R0005`, status 2 (R18, R19), under `run` and natively, and Pappaya then writes that abort's `run` object and the end line, as Writing says.",
];

const OBJECTS_PART: &str = "Objects";
const FILE_START_SAYS: &str = "A core diagnostic of an English program during checking is placed at the sentence that made the construct (E15.2); else, when no sentence made it, at the program's last sentence; else, when the program has no sentence at all, at the start of its first file: `file` is that file, `range` runs from line 1, column 1 to line 1, column 1, and `chapter` and `sentence` are `null`.";

const ENGLISH_PART: &str = "English refusals";
const ENGLISH_PART_SAYS: [&str; 2] = [
    "An English refusal's `range` is the span the refusal blames. A core diagnostic of an English program keeps its core `code` and `rule`, such as `E0105` and `core:R7`. Its `fix` is `null` when the text form shows no `= fix:` line (E15.4), and otherwise `{\"message\":S,\"edits\":[{\"range\":R,\"replacement\":S}]}` with exactly one edit, where S is that line's sentence and R runs from the refused sentence's first word, after any step number, to its end. R is not `range`: the example of an English program refused with a fix blames a name and replaces its whole step, keeping the step's number.",
    "What each form carries for an English program:",
];
const FORM_COLUMNS: [&str; 2] = ["Form", "What it carries"];
const FORMS: [[&str; 2]; 3] = [
    [
        "Text on standard error",
        "every refusal in E15.3's order, each with its heading, its code and rule, a core diagnostic's showing `E15` in their place, and a `= fix:` line when a sentence works, then the line saying reading stopped when the cap stopped it",
    ],
    [
        "This format",
        "one object for each refusal of that list, its `fix` as above, and `stopped` `true` exactly when the cap stopped the reading",
    ],
    ["`check --json`", "the first refusal alone, with no `fix`"],
];
const STEP_NUMBER: &str = "1. ";

const ORDER_PART: &str = "Order";
const ENGLISH_ORDER_SAYS: &str =
    "An English program: one object for each refusal of the list E15.3 gives, in its order.";

const LEGACY_ENGLISH_SAYS: [&str; 2] = [
    "holding its first refusal only, even once more are reported, and never a `fix`",
    "`heading` (the text form's first line, which for a core diagnostic keeps its core code and rule, such as `E0105 (R7)`, where the text form shows `E15` (E15.2))",
];

const EXAMPLES_PART: &str = "Examples";
const EXAMPLES_LISTED: &str = "a strict program refused with a fix, an English program refused, an English program refused with a fix, a core diagnostic at the start of an English program's first file, a run-time abort, a host failure, a usage error, a toolchain error, an internal error, an output record whose text reads like an end line, an output record with no line end, an end line with `stopped` false and an end line with `stopped` true";

const LEGACY_PART: &str = "The check --json document";

const TODAY: &str = "`check`, `run` and `build` take `--diagnostics json`. A failed toolchain probe reports stage `toolchain`. A file error during a build reports stage `build`. Both exit with status 74. Set `PAPPAYA_DIAGNOSTICS=json` when running a newly built native executable to request the same record format. Other values keep the text format.";
const FLAG: &str = "--diagnostics";
const NATIVE_SWITCH: &str = "PAPPAYA_DIAGNOSTICS";
const COMMANDS_WITH_THE_FLAG: [&str; 3] = ["check", "run", "build"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Case {
    StrictWithFix,
    English,
    EnglishWithFix,
    EnglishAtFileStart,
    RunTimeStop,
    HostFailure,
    Usage,
    Toolchain,
    Internal,
    OutputLikeEndLine,
    OutputWithoutLineEnd,
    EndNotStopped,
    EndStopped,
}

const DOCUMENTED_CASES: [Case; 13] = [
    Case::StrictWithFix,
    Case::English,
    Case::EnglishWithFix,
    Case::EnglishAtFileStart,
    Case::RunTimeStop,
    Case::HostFailure,
    Case::Usage,
    Case::Toolchain,
    Case::Internal,
    Case::OutputLikeEndLine,
    Case::OutputWithoutLineEnd,
    Case::EndNotStopped,
    Case::EndStopped,
];

#[derive(Debug, PartialEq)]
struct Stream {
    program_errors: String,
    diagnostics: Vec<Value>,
    stopped: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Cut {
    NoEndLine,
    NotJson(usize),
    Miscounted,
    InvalidRecord(usize),
}

fn schema() -> Schema {
    let root: Value = serde_json::from_str(&read(SCHEMA)).expect("the schema is JSON");
    Schema::new(root).unwrap_or_else(|unreadable| panic!("{unreadable:?}"))
}

fn examples() -> Vec<Value> {
    let lines = read(EXAMPLES);
    assert!(lines.ends_with('\n'), "{EXAMPLES} ends each line with \\n");
    lines
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|error| panic!("{line}: {error}")))
        .collect()
}

fn definition_of(line: &Value) -> &'static str {
    if line.get("end").is_some() {
        "end"
    } else if line.get("output").is_some() {
        "output"
    } else {
        "diagnostic"
    }
}

fn case(line: &Value) -> Case {
    match definition_of(line) {
        "end" if line["stopped"] == json!(true) => Case::EndStopped,
        "end" => Case::EndNotStopped,
        "output" => {
            let carried = line["output"].as_str().expect("output text");
            match carried.strip_suffix('\n') {
                None => Case::OutputWithoutLineEnd,
                Some(written) if definition_of(&json_line(written)) == "end" => {
                    Case::OutputLikeEndLine
                }
                Some(_) => panic!("no documented case is {line}"),
            }
        }
        _ => diagnostic_case(line),
    }
}

fn diagnostic_case(line: &Value) -> Case {
    match (line["stage"].as_str(), line["fix"].is_null()) {
        (Some("parse" | "check"), false) => Case::StrictWithFix,
        (Some("english"), _) if line["sentence"].is_null() => Case::EnglishAtFileStart,
        (Some("english"), false) => Case::EnglishWithFix,
        (Some("english"), true) => Case::English,
        (Some("run"), _) => Case::RunTimeStop,
        (Some("host"), _) => Case::HostFailure,
        (Some("usage"), _) => Case::Usage,
        (Some("toolchain"), _) => Case::Toolchain,
        (Some("internal"), _) => Case::Internal,
        _ => panic!("no documented case is {line}"),
    }
}

fn json_line(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or(Value::Null)
}

fn read_stream(standard_error: &str) -> Result<Stream, Cut> {
    let mut lines = Vec::new();
    for (index, line) in standard_error.split_inclusive('\n').enumerate() {
        let complete = line.strip_suffix('\n').ok_or(Cut::NotJson(index))?;
        lines.push(serde_json::from_str::<Value>(complete).map_err(|_| Cut::NotJson(index))?);
    }
    let (end, records) = lines.split_last().ok_or(Cut::NoEndLine)?;
    if definition_of(end) != "end" {
        return Err(Cut::NoEndLine);
    }
    let schema = schema();
    for (index, record) in lines.iter().enumerate() {
        if !schema.problems(record).is_empty()
            || (index < records.len() && definition_of(record) == "end")
        {
            return Err(Cut::InvalidRecord(index));
        }
    }
    let program_errors = records
        .iter()
        .filter_map(|record| record["output"].as_str())
        .collect();
    let diagnostics: Vec<Value> = records
        .iter()
        .filter(|record| definition_of(record) == "diagnostic")
        .cloned()
        .collect();
    if end["count"].as_u64() != Some(diagnostics.len() as u64) {
        return Err(Cut::Miscounted);
    }
    Ok(Stream {
        program_errors,
        diagnostics,
        stopped: end["stopped"] == json!(true),
    })
}

fn output_record(text: &str) -> Value {
    json!({"version": 1, "output": text})
}

fn stream_of(records: &[&Value]) -> String {
    records.iter().map(|record| format!("{record}\n")).collect()
}

fn example(wanted: Case) -> Value {
    examples()
        .into_iter()
        .find(|line| case(line) == wanted)
        .unwrap_or_else(|| panic!("no example of {wanted:?}"))
}

fn section_of<'t>(text: &'t str, title: &str) -> &'t str {
    let titled: Vec<&str> = sections(text)
        .into_iter()
        .filter(|(name, _)| name == title)
        .map(|(_, body)| body)
        .collect();
    match titled.as_slice() {
        [body] => body,
        _ => panic!("{FORMAT} has {} parts titled {title:?}", titled.len()),
    }
}

fn visible_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut open = String::new();
    for event in Parser::new_ext(text, Options::ENABLE_TABLES) {
        match event {
            Event::Text(words) => open.push_str(&words),
            Event::Code(code) => open.push_str(&format!("`{code}`")),
            Event::SoftBreak | Event::HardBreak => open.push(' '),
            Event::Start(Tag::Item | Tag::Paragraph | Tag::TableCell)
            | Event::End(TagEnd::Item | TagEnd::Paragraph | TagEnd::TableCell) => {
                let finished = std::mem::take(&mut open).trim().to_string();
                if !finished.is_empty() {
                    blocks.push(finished);
                }
            }
            _ => {}
        }
    }
    blocks
}

fn fenced_blocks(part: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut open: Option<Vec<&str>> = None;
    for line in part.lines() {
        match (line == "```", open.take()) {
            (true, None) => open = Some(Vec::new()),
            (true, Some(lines)) => blocks.push(lines.join("\n")),
            (false, Some(mut lines)) => {
                lines.push(line);
                open = Some(lines);
            }
            (false, None) => {}
        }
    }
    blocks
}

fn lines_named(program: &str) -> String {
    let named: Vec<String> = program
        .lines()
        .map(|line| {
            if line.is_empty() {
                "an empty line".to_string()
            } else {
                format!("`{line}`")
            }
        })
        .collect();
    let (last, rest) = named.split_last().expect("a program has lines");
    format!("{} and {last}, one line each", rest.join(", "))
}

fn rust_files_naming(folder: &Path, word: &str, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let candidate = entry.path();
        if candidate.is_dir() {
            rust_files_naming(&candidate, word, found);
        } else if candidate
            .extension()
            .is_some_and(|extension| extension == "rs")
            && fs::read_to_string(&candidate).is_ok_and(|source| source.contains(word))
        {
            found.push(candidate.display().to_string());
        }
    }
}

fn without(mut line: Value, field: &str) -> Value {
    line.as_object_mut().expect("an object").remove(field);
    line
}

fn with(mut line: Value, field: &str, value: Value) -> Value {
    line.as_object_mut()
        .expect("an object")
        .insert(field.to_string(), value);
    line
}

fn faults_at(problems: &[Problem], at: &str) -> Vec<Fault> {
    problems
        .iter()
        .filter(|problem| problem.at == at)
        .map(|problem| problem.fault.clone())
        .collect()
}

fn reasons(unreadable: &[Unreadable]) -> Vec<(String, String, Why)> {
    unreadable
        .iter()
        .map(|reason| (reason.at.clone(), reason.keyword.clone(), reason.why))
        .collect()
}

fn status_of(error: &BuildError) -> String {
    error.exit_status().to_string()
}

#[test]
fn the_format_its_schema_and_its_examples_are_checked_in_and_listed() {
    let listed = read(SPEC_README);
    for relative in [FORMAT, SCHEMA, EXAMPLES] {
        assert!(
            repo_root().join(relative).is_file(),
            "{relative} is checked in"
        );
        let name = Path::new(relative)
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a file name");
        assert!(
            listed
                .lines()
                .any(|row| row.starts_with(&format!("| `{name}` |"))),
            "{SPEC_README} has a row for `{name}`"
        );
    }
}

#[test]
fn r16_and_e15_each_name_the_format_in_visible_text() {
    let core = visible_blocks(&read(CORE_CHAPTER));
    let english = visible_blocks(&read(ENGLISH_CHAPTER));
    for (chapter, blocks) in [(CORE_CHAPTER, &core), (ENGLISH_CHAPTER, &english)] {
        let naming: Vec<&String> = blocks
            .iter()
            .filter(|block| block.contains(FORMAT_NAME))
            .collect();
        assert_eq!(
            naming.len(),
            1,
            "{chapter} names the format once: {naming:?}"
        );
    }
    assert!(
        core.iter().any(|block| block == R16_SHOWN),
        "R16's first line"
    );
    assert!(
        english
            .iter()
            .any(|block| block.starts_with(E15_1_STARTS) && block.ends_with(E15_1_ENDS)),
        "E15.1's last clause"
    );
}

#[test]
fn a_reference_hidden_from_the_reader_is_not_found() {
    let core = read(CORE_CHAPTER);
    let heading = "**R16 Diagnostics.**";
    let hidden = core
        .replacen(heading, &format!("<!--\n{heading}"), 1)
        .replacen("- **Codes:**", "-->\n- **Codes:**", 1);
    assert!(hidden.contains(FORMAT_NAME));
    assert!(
        !visible_blocks(&hidden)
            .iter()
            .any(|block| block.contains(FORMAT_NAME)),
        "a comment opened before R16's heading hides its reference"
    );
    let english = read(ENGLISH_CHAPTER);
    let inline = english.replacen(
        "(`spec/diagnostics-v1.md`)",
        "<!-- (`spec/diagnostics-v1.md`) -->",
        1,
    );
    assert!(
        !visible_blocks(&inline)
            .iter()
            .any(|block| block.contains(FORMAT_NAME)),
        "an inline comment hides E15's reference"
    );
}

#[test]
fn the_format_states_the_end_line_rule_case_by_case() {
    let format = read(FORMAT);
    let section = part(
        &format,
        END_LINE_PART,
        Some(BEFORE_END_LINE),
        Some(AFTER_END_LINE),
    )
    .unwrap_or_else(|placement: Placement| panic!("{FORMAT}: the end line part is {placement:?}"));
    let shown = rendered(section);
    assert_eq!(shown.html, Vec::<String>::new(), "the part holds no HTML");
    let no_rustc = BuildError::NoRustc(String::new());
    let not_pinned = BuildError::NotPinned(String::new());
    let clash = BuildError::Clash(String::new(), None);
    let refused_rust = BuildError::Rustc {
        stage: "",
        output: String::new(),
        source: String::new(),
        named: Named::InStrictCode(Vec::new()),
        saved: None,
    };
    let files = BuildError::Files(String::new(), None);
    assert_eq!(clash.exit_status(), EXIT_USAGE, "a clash is a usage error");
    assert_eq!(
        not_pinned.exit_status(),
        no_rustc.exit_status(),
        "one status for no rustc and a rustc not pinned"
    );
    let succeeded = EXIT_SUCCESS.to_string();
    let rejected = EXIT_REJECTED.to_string();
    let aborted = EXIT_ABORT.to_string();
    let host = HOST_FAILURE_STATUS.to_string();
    let launch = format!("{aborted}, and {host} once native resource checks are implemented");
    let usage = status_of(&clash);
    let unreadable = EXIT_UNREADABLE.to_string();
    let internal = EXIT_INTERNAL_ERROR.to_string();
    let files_status = status_of(&files);
    let probe_status = status_of(&BuildError::Probe(String::new()));
    let unpinned_status = status_of(&not_pinned);
    let refused_status = status_of(&refused_rust);
    let native_panic = NATIVE_PANIC_STATUS.to_string();
    let signalled = "none from Pappaya: the signal ends it";
    let want: Vec<[&str; 3]> = vec![
        [
            "nothing to report: a program `check` accepts or `build` builds",
            &succeeded,
            "the end line alone, N 0",
        ],
        [
            "a program that runs to its end under `run` or natively (R19)",
            "the status R19 gives",
            "its output records in write order, then the end line, N 0",
        ],
        [
            "a program refused at `parse`, `check` or `english`, by any of the three commands",
            &rejected,
            "each of its diagnostics, in the order above, then the end line",
        ],
        [
            "a run-time abort, under `run` or natively",
            &aborted,
            "its output records in write order; then, after the held output R19's table delivers, one `run` object, then the end line",
        ],
        [
            "a host failure the host catches, under `run` or natively, once a mode gives it (Limits)",
            &host,
            "its output records in write order; then, after the held output R19's table delivers, one `host` object, then the end line",
        ],
        [
            "a native binary whose program thread the system refuses at start (Limits)",
            &launch,
            "one `host` object, then the end line",
        ],
        [
            "a command line Pappaya refuses, a destination of `build` that clashes with the program's files included",
            &usage,
            "one `usage` object, then the end line",
        ],
        [
            "an input file Pappaya cannot read",
            &unreadable,
            "one `usage` object, then the end line",
        ],
        [
            "a file of the build that cannot be read, written, walked or made",
            &files_status,
            "one `build` object, then the end line",
        ],
        [
            "no rustc to run, or a rustc that is not the pinned one, a rustup root inside the program's tree included",
            &unpinned_status,
            "one `toolchain` object, then the end line",
        ],
        [
            "rustc refusing the code Pappaya made",
            &refused_status,
            "one `toolchain` object, then the end line",
        ],
        [
            "a probe of the toolchain failing",
            &probe_status,
            "one `toolchain` object, then the end line",
        ],
        [
            "`pappaya` panicking, which its panic hook catches",
            &internal,
            "any output records written before it, then one `internal` object, then the end line",
        ],
        [
            "`run` stopping on a malformed halt: a program its checker did not accept, a length that does not fit in an `Int`, or a value that does not fit in one allocation (a list or a text)",
            &aborted,
            "its output records in write order, then one `internal` object, then the end line",
        ],
        [
            "a native binary's program thread ending in a panic",
            &native_panic,
            "its output records in write order, then one `internal` object, then the end line",
        ],
        ["a process ended by a signal", signalled, "no end line"],
        [
            "an allocation a native binary is refused, which Rust's allocator ends with its abort signal (Limits)",
            signalled,
            "no end line",
        ],
    ];
    let want: Vec<Vec<String>> = want
        .iter()
        .map(|row| row.iter().map(|text| text.to_string()).collect())
        .collect();
    let found: Vec<Vec<String>> = rows(&shown, &END_LINE_COLUMNS)
        .expect("one table of exits")
        .iter()
        .map(|row| {
            (0..END_LINE_COLUMNS.len())
                .map(|at| cell(row, at).to_string())
                .collect()
        })
        .collect();
    assert_eq!(found, want);
    let said = shown.paragraphs.join(" ");
    for sentence in END_LINE_SAYS {
        assert!(
            said_in(&said, sentence),
            "the end line part says {sentence:?}"
        );
    }
}

#[test]
fn the_format_states_when_a_failed_write_makes_the_status_74() {
    let format = read(FORMAT);
    let shown = rendered(section_of(&format, WRITING_PART));
    assert_eq!(shown.paragraphs, [WRITING_SAYS]);
    assert!(WRITING_SAYS.contains(&format!("makes the exit status {EXIT_UNREPORTED}.")));
    assert!(OUTPUT_SAYS[3].contains(&format!("status {EXIT_ABORT} (R18, R19)")));
}

#[test]
fn the_program_standard_error_is_carried_so_no_program_line_reads_as_a_record() {
    let format = read(FORMAT);
    let shown = rendered(section_of(&format, OUTPUT_PART));
    let said = shown.paragraphs.join(" ");
    for sentence in OUTPUT_SAYS {
        assert!(said_in(&said, sentence), "the part says {sentence:?}");
    }
    let schema = schema();
    let forged = example(Case::OutputLikeEndLine);
    let unended = example(Case::OutputWithoutLineEnd);
    let forged_text = forged["output"].as_str().expect("output text");
    let unended_text = unended["output"].as_str().expect("output text");
    let forged_line = json_line(forged_text.trim_end_matches('\n'));
    assert_eq!(
        schema.problems_as("end", &forged_line),
        Vec::<Problem>::new()
    );
    for record in [&forged, &unended] {
        assert_eq!(schema.problems_as("output", record), Vec::<Problem>::new());
        assert_ne!(schema.problems_as("end", record), Vec::<Problem>::new());
    }
    let end = example(Case::EndNotStopped);
    let abort = example(Case::RunTimeStop);
    let stream = stream_of(&[&forged, &unended, &abort, &end]);
    assert_eq!(
        read_stream(&stream),
        Ok(Stream {
            program_errors: format!("{forged_text}{unended_text}"),
            diagnostics: vec![abort.clone()],
            stopped: false,
        })
    );
    assert_eq!(
        read_stream(forged_text),
        Ok(Stream {
            program_errors: String::new(),
            diagnostics: Vec::new(),
            stopped: false,
        }),
        "written bare, the program's line would read as a finished run"
    );
    assert_eq!(read_stream(&format!("{forged}\n")), Err(Cut::NoEndLine));
    let cut_mid_line = &stream[..stream.len() - 1];
    assert_eq!(read_stream(cut_mid_line), Err(Cut::NotJson(3)));
    assert_eq!(
        read_stream(&format!("{forged}\n{end}\n")),
        Err(Cut::Miscounted)
    );
    let working = output_record("working\n");
    let error_line = output_record("error: no such file\n");
    let finished = with(end.clone(), "count", json!(0));
    for record in [&working, &error_line, &finished] {
        assert_eq!(schema.problems(record), Vec::<Problem>::new(), "{record}");
    }
    assert_eq!(
        read_stream(&stream_of(&[&working, &error_line, &finished])),
        Ok(Stream {
            program_errors: "working\nerror: no such file\n".to_string(),
            diagnostics: Vec::new(),
            stopped: false,
        }),
        "a run that finishes with an `error:` line"
    );
    assert_eq!(
        read_stream(&stream_of(&[&working, &abort, &end])),
        Ok(Stream {
            program_errors: "working\n".to_string(),
            diagnostics: vec![abort.clone()],
            stopped: false,
        }),
        "a `Stderr` write, then an abort"
    );
}

#[test]
fn a_core_diagnostic_with_no_sentence_is_placed_at_the_start_of_the_first_file() {
    let format = read(FORMAT);
    let shown = rendered(section_of(&format, OBJECTS_PART));
    assert!(
        shown
            .paragraphs
            .iter()
            .any(|paragraph| paragraph == FILE_START_SAYS),
        "the Objects part places it"
    );
    let line = example(Case::EnglishAtFileStart);
    let start = json!({"line": 1, "column": 1});
    assert_eq!(line["range"], json!({"start": start, "end": start}));
    assert_eq!(
        (&line["chapter"], &line["sentence"]),
        (&Value::Null, &Value::Null)
    );
    assert!(
        line["code"]
            .as_str()
            .is_some_and(|code| code.starts_with(['P', 'E']))
    );
}

#[test]
fn an_english_program_gives_its_list_of_refusals_each_with_its_fix_and_core_code() {
    let format = read(FORMAT);
    let shown = rendered(section_of(&format, ENGLISH_PART));
    assert!(shown.html.is_empty(), "{:?}", shown.html);
    assert_eq!(shown.paragraphs, ENGLISH_PART_SAYS);
    let found: Vec<Vec<String>> = rows(&shown, &FORM_COLUMNS)
        .expect("one table of forms")
        .iter()
        .map(|row| {
            (0..FORM_COLUMNS.len())
                .map(|at| cell(row, at).to_string())
                .collect()
        })
        .collect();
    assert_eq!(found, FORMS);
    assert!(
        visible_blocks(section_of(&format, ORDER_PART))
            .iter()
            .any(|block| block == ENGLISH_ORDER_SAYS),
        "the Order part gives an English program's list"
    );
    let legacy = visible_blocks(section_of(&format, LEGACY_PART));
    for phrase in LEGACY_ENGLISH_SAYS {
        assert!(
            legacy.iter().any(|block| said_in(block, phrase)),
            "the check --json part says {phrase:?}"
        );
    }
}

#[test]
fn an_english_fix_is_null_or_one_edit_over_the_whole_refused_sentence() {
    assert_eq!(example(Case::English)["fix"], Value::Null);
    let fixed = example(Case::EnglishWithFix);
    let fix = &fixed["fix"];
    let edits = fix["edits"].as_array().expect("the fix's edits");
    let [edit] = edits.as_slice() else {
        panic!("one edit: {fix}");
    };
    assert_eq!(edit["replacement"], fix["message"]);
    assert_ne!(edit["range"], fixed["range"]);
    assert_eq!(
        edit["range"]["start"]["line"],
        fixed["range"]["start"]["line"]
    );
    assert_eq!(
        edit["range"]["start"]["column"],
        json!(STEP_NUMBER.chars().count() + 1)
    );
    assert!(
        edit["range"]["start"]["column"].as_u64() < fixed["range"]["start"]["column"].as_u64()
            && edit["range"]["end"]["column"].as_u64() > fixed["range"]["end"]["column"].as_u64(),
        "the edit covers the blamed name and more: {fixed}"
    );
    let schema = schema();
    let core = with(
        with(example(Case::English), "code", json!("E0105")),
        "rule",
        json!("core:R7"),
    );
    assert_eq!(schema.problems(&core), Vec::<Problem>::new(), "{core}");
    assert_eq!(case(&core), Case::English);
}

#[test]
fn the_schema_reads_with_only_the_keywords_and_operands_its_reader_checks() {
    schema();
    let other_draft = "http://json-schema.org/draft-07/schema#";
    for (refused, at, keyword, why) in [
        (
            json!({"$schema": DRAFT, "format": "date"}),
            "#",
            "format",
            Why::UnknownKeyword,
        ),
        (
            json!({"$schema": DRAFT, "$ref": "#/$defs/missing"}),
            "#",
            "$ref",
            Why::NoDefinition,
        ),
        (
            json!({"$schema": DRAFT, "then": {"type": "null"}}),
            "#",
            "then",
            Why::ThenWithoutIf,
        ),
        (
            json!({"$schema": DRAFT, "properties": {"a": {"$defs": {}}}}),
            "#/properties/a",
            "$defs",
            Why::UnknownKeyword,
        ),
        (
            json!({"$schema": DRAFT, "type": 1}),
            "#",
            "type",
            Why::BadOperand,
        ),
        (
            json!({"$schema": DRAFT, "type": []}),
            "#",
            "type",
            Why::BadOperand,
        ),
        (
            json!({"$schema": DRAFT, "required": "version"}),
            "#",
            "required",
            Why::BadOperand,
        ),
        (
            json!({"$schema": DRAFT, "required": ["a", "a"]}),
            "#",
            "required",
            Why::BadOperand,
        ),
        (
            json!({"$schema": DRAFT, "minLength": -1}),
            "#",
            "minLength",
            Why::BadOperand,
        ),
        (
            json!({"$schema": DRAFT, "minItems": 1.5}),
            "#",
            "minItems",
            Why::BadOperand,
        ),
        (
            json!({"$schema": DRAFT, "minimum": "1"}),
            "#",
            "minimum",
            Why::BadOperand,
        ),
        (
            json!({"$schema": DRAFT, "pattern": "("}),
            "#",
            "pattern",
            Why::BadOperand,
        ),
        (
            json!({"$schema": DRAFT, "enum": []}),
            "#",
            "enum",
            Why::BadOperand,
        ),
        (
            json!({"$schema": DRAFT, "oneOf": {}}),
            "#",
            "oneOf",
            Why::BadOperand,
        ),
        (
            json!({"$schema": DRAFT, "allOf": [1]}),
            "#",
            "allOf",
            Why::BadOperand,
        ),
        (
            json!({"$schema": DRAFT, "properties": {"a": 1}}),
            "#",
            "properties",
            Why::BadOperand,
        ),
        (
            json!({"$schema": DRAFT, "items": "x"}),
            "#",
            "items",
            Why::BadOperand,
        ),
        (
            json!({"$schema": other_draft}),
            "#",
            "$schema",
            Why::OtherDraft,
        ),
        (json!({}), "#", "$schema", Why::OtherDraft),
    ] {
        let read = Schema::new(refused.clone())
            .map(|_| ())
            .map_err(|found| reasons(&found));
        assert_eq!(
            read,
            Err(vec![(at.to_string(), keyword.to_string(), why)]),
            "{refused}"
        );
    }
}

#[test]
fn const_and_enum_compare_numbers_as_the_draft_does() {
    let numbers = Schema::new(json!({
        "$schema": DRAFT,
        "properties": {
            "whole": {"const": 1},
            "listed": {"enum": [1, "one"]},
            "fraction": {"const": 1.0},
            "nested": {"const": [1, {"a": 2}]}
        }
    }))
    .unwrap_or_else(|unreadable| panic!("{unreadable:?}"));
    for (value, problems) in [
        (json!({"whole": 1.0}), Vec::new()),
        (json!({"listed": 1.0}), Vec::new()),
        (json!({"fraction": 1}), Vec::new()),
        (json!({"nested": [1.0, {"a": 2.0}]}), Vec::new()),
        (
            json!({"whole": 1.5}),
            vec![Problem {
                at: "/whole".to_string(),
                fault: Fault::Const,
            }],
        ),
        (
            json!({"listed": "1"}),
            vec![Problem {
                at: "/listed".to_string(),
                fault: Fault::Enum,
            }],
        ),
    ] {
        assert_eq!(numbers.problems(&value), problems, "{value}");
    }
    let end = with(example(Case::EndNotStopped), "version", json!(1.0));
    assert_eq!(schema().problems(&end), Vec::<Problem>::new());
}

#[test]
fn every_example_line_fits_the_schema_in_the_documented_order() {
    let schema = schema();
    let lines = examples();
    for line in &lines {
        assert_eq!(schema.problems(line), Vec::<Problem>::new(), "{line}");
    }
    assert_eq!(
        lines.iter().map(case).collect::<Vec<Case>>(),
        DOCUMENTED_CASES
    );
    let format = read(FORMAT);
    let listed = section_of(&format, EXAMPLES_PART);
    assert!(listed.contains(EXAMPLES_LISTED), "{listed}");
}

#[test]
fn a_line_without_its_version_is_refused() {
    let schema = schema();
    for line in examples() {
        let broken = without(line.clone(), "version");
        assert_ne!(schema.problems(&broken), Vec::<Problem>::new(), "{broken}");
        assert_eq!(
            faults_at(&schema.problems_as(definition_of(&line), &broken), ""),
            [Fault::Required("version".to_string())],
            "{broken}"
        );
    }
}

#[test]
fn each_rule_of_the_schema_refuses_a_line_that_breaks_it() {
    let schema = schema();
    let strict = example(Case::StrictWithFix);
    let usage = example(Case::Usage);
    let internal = example(Case::Internal);
    let output = example(Case::OutputWithoutLineEnd);
    let end = example(Case::EndNotStopped);
    let mut column_zero = strict.clone();
    column_zero["range"]["start"]["column"] = json!(0);
    let mut no_edits = strict.clone();
    no_edits["fix"]["edits"] = json!([]);
    for (definition, broken, at, fault) in [
        (
            "diagnostic",
            with(strict.clone(), "version", json!(2)),
            "/version",
            Fault::Const,
        ),
        (
            "diagnostic",
            with(strict.clone(), "stage", json!("lint")),
            "/stage",
            Fault::Enum,
        ),
        (
            "diagnostic",
            with(strict.clone(), "severity", json!("warning")),
            "/severity",
            Fault::Const,
        ),
        (
            "diagnostic",
            with(strict.clone(), "message", json!("")),
            "/message",
            Fault::MinLength,
        ),
        (
            "diagnostic",
            with(strict.clone(), "notes", json!([])),
            "",
            Fault::Additional("notes".to_string()),
        ),
        (
            "diagnostic",
            without(strict.clone(), "fix"),
            "",
            Fault::Required("fix".to_string()),
        ),
        (
            "diagnostic",
            with(strict.clone(), "code", json!("G0006")),
            "/code",
            Fault::Pattern,
        ),
        (
            "diagnostic",
            with(strict.clone(), "rule", json!("R4")),
            "/rule",
            Fault::Pattern,
        ),
        (
            "diagnostic",
            with(strict.clone(), "rule", Value::Null),
            "/rule",
            Fault::Type,
        ),
        (
            "diagnostic",
            with(strict.clone(), "sentence", json!(0)),
            "/sentence",
            Fault::Minimum,
        ),
        ("diagnostic", column_zero, "/range", Fault::OneOf(0)),
        ("diagnostic", no_edits, "/fix", Fault::OneOf(0)),
        (
            "diagnostic",
            with(
                with(usage.clone(), "code", json!("E0100")),
                "rule",
                json!("core:R1"),
            ),
            "/code",
            Fault::Type,
        ),
        (
            "diagnostic",
            with(
                with(internal.clone(), "code", json!("R0001")),
                "rule",
                json!("core:R1"),
            ),
            "/code",
            Fault::Type,
        ),
        (
            "output",
            with(output.clone(), "output", json!(1)),
            "/output",
            Fault::Type,
        ),
        (
            "output",
            with(output.clone(), "end", json!(true)),
            "",
            Fault::Additional("end".to_string()),
        ),
        (
            "end",
            with(end.clone(), "count", json!(-1)),
            "/count",
            Fault::Minimum,
        ),
        (
            "end",
            with(end.clone(), "stopped", json!("no")),
            "/stopped",
            Fault::Type,
        ),
        (
            "end",
            without(end.clone(), "stopped"),
            "",
            Fault::Required("stopped".to_string()),
        ),
    ] {
        assert_ne!(schema.problems(&broken), Vec::<Problem>::new(), "{broken}");
        let found = schema.problems_as(definition, &broken);
        assert_eq!(faults_at(&found, at), [fault], "{broken}: {found:?}");
    }
}

#[test]
fn the_check_json_examples_are_the_legacy_golden_documents() {
    let format = read(FORMAT);
    let part = section_of(&format, LEGACY_PART);
    let blocks = fenced_blocks(part);
    let goldens = [
        ("program.papx", STRICT_PROGRAM, STRICT_JSON),
        ("main.pap", ENGLISH_TWICE, ENGLISH_TWICE_JSON),
    ];
    assert_eq!(blocks.len(), goldens.len(), "{part}");
    for ((file, program, golden), block) in goldens.into_iter().zip(&blocks) {
        assert!(
            part.contains(&format!("`{file}` holding {}", lines_named(program))),
            "the part names each line of {file}"
        );
        assert_eq!(format!("{block}\n"), golden);
    }
}

#[test]
fn the_commands_take_the_format_and_only_the_runtime_reads_the_native_switch() {
    let format = read(FORMAT);
    assert!(format.contains(TODAY), "the format says what holds today");
    let commands = command_names();
    for command in COMMANDS_WITH_THE_FLAG {
        assert!(commands.iter().any(|name| name == command), "{command}");
        assert!(help(&[command]).contains(FLAG), "`{command}` takes {FLAG}");
    }
    let mut readers = Vec::new();
    for crate_folder in fs::read_dir(repo_root().join("crates")).expect("crates") {
        rust_files_naming(
            &crate_folder.expect("a crate").path().join("src"),
            NATIVE_SWITCH,
            &mut readers,
        );
    }
    assert_eq!(
        readers,
        [repo_root()
            .join("crates/pappaya-rt/src/diagnostics.rs")
            .display()
            .to_string()],
        "{NATIVE_SWITCH} belongs to the native runtime alone"
    );
}

fn finished(command: &mut Command) -> Output {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    bounded::output(bounded::started(command))
}

fn built_native(scratch: &Scratch, file: &str) -> Command {
    let cache = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache");
    let built = finished(
        command::pappaya()
            .current_dir(scratch.dir())
            .env(pappaya_rust::build::CACHE_VARIABLE, cache)
            .args(["build", file, "-o", "native"]),
    );
    assert!(built.status.success(), "{built:?}");
    let mut native = Command::new(scratch.dir().join("native"));
    native.current_dir(scratch.dir()).env_remove(NATIVE_SWITCH);
    native
}

fn native_records(output: &Output) -> Vec<Value> {
    let stderr = std::str::from_utf8(&output.stderr).expect("UTF-8 diagnostics");
    assert_eq!(pappaya_diag::escaped_where_unseen(stderr), stderr);
    let stream = read_stream(stderr).expect("a complete diagnostic stream");
    assert!(!stream.stopped);
    stderr
        .lines()
        .map(|line| serde_json::from_str(line).expect("a checked record"))
        .collect()
}

fn native_and_run(scratch: &Scratch, file: &str, arguments: &[&str], expected: i32) -> Vec<Value> {
    let mut native = built_native(scratch, file);
    native.args(arguments);
    let mut run = command::pappaya();
    run.current_dir(scratch.dir()).arg("run");
    let plain = finished(
        command::pappaya()
            .current_dir(scratch.dir())
            .env(NATIVE_SWITCH, "json")
            .args(["run", file])
            .args(arguments),
    );
    assert_eq!(plain.status.code(), Some(expected), "{plain:?}");
    assert_eq!(finished(&mut native), plain);
    assert_eq!(finished(native.env(NATIVE_SWITCH, "JSON")), plain);
    let interpreted = finished(run.args(["--diagnostics", "json", file]).args(arguments));
    let binary = finished(native.env(NATIVE_SWITCH, "json"));
    assert_eq!(binary.status.code(), Some(expected), "{binary:?}");
    assert_eq!(binary.status, interpreted.status);
    assert_eq!(binary.stdout, plain.stdout);
    let records = native_records(&binary);
    assert_eq!(records, native_records(&interpreted));
    records
}

#[test]
fn one_exit_status_can_describe_two_different_outcomes() {
    let returned = output_record("error: missing row\n");
    let end = example(Case::EndNotStopped);
    let zero = with(end.clone(), "count", json!(0));
    let ordinary = stream_of(&[&returned, &zero]);
    let panic = example(Case::Internal);
    let fault = stream_of(&[&returned, &panic, &end]);
    let abort = example(Case::RunTimeStop);
    let stop = stream_of(&[&abort, &end]);
    let host = example(Case::HostFailure);
    let refused = stream_of(&[&host, &end]);
    for (status, log, stage) in [
        (1, &ordinary, None),
        (1, &fault, Some("internal")),
        (2, &stop, Some("run")),
        (2, &refused, Some("host")),
        (2, &fault, Some("internal")),
    ] {
        let stream = read_stream(log).expect("complete records");
        let actual = stream.diagnostics.first().and_then(|d| d["stage"].as_str());
        assert_eq!(actual, stage, "status {status}, {log}");
    }
    let fake = output_record(&ordinary);
    assert_eq!(
        read_stream(&stream_of(&[&fake, &zero]))
            .unwrap()
            .program_errors,
        ordinary
    );
    assert_eq!(
        read_stream(&format!("{ordinary}{zero}\n")),
        Err(Cut::InvalidRecord(1))
    );
    let malformed = with(zero.clone(), "end", json!(false));
    assert_eq!(
        read_stream(&stream_of(&[&returned, &malformed])),
        Err(Cut::InvalidRecord(1))
    );
    assert_eq!(
        read_stream(&stream_of(&[&returned, &end])),
        Err(Cut::Miscounted)
    );
    assert_eq!(read_stream(&stream_of(&[&returned])), Err(Cut::NoEndLine));
}

#[test]
fn native_json_reports_strict_and_english_aborts_at_the_original_places() {
    let scratch = Scratch::new();
    scratch.file("abort.papx", "function divide(a: Int, b: Int) -> Int {\n    let unused = 0;\n    return a / b;\n}\n\nfunction main(out: Stdout, err: Stderr) {\n    print(out, \"before\");\n    write(err, \"partial\");\n    let quotient = divide(1, 0);\n}\n");
    let strict = native_and_run(&scratch, "abort.papx", &[], 2);
    assert_eq!(
        strict,
        [
            output_record("partial"),
            example(Case::RunTimeStop),
            example(Case::EndNotStopped)
        ]
    );
    scratch.file("app/main.pap", "Say \"before\".\nShow using 2.\n");
    scratch.file("app/helper.pap", "# Items\nTo show using count (number):\n1. Let the xs be a list of 4.\n2. Say the item at position the count in the\n   xs.\n");
    let english = native_and_run(&scratch, "app", &[], 2);
    assert_eq!(english[0]["code"], "R0002");
    assert_eq!(english[0]["file"], "helper.pap");
    assert_eq!(english[0]["chapter"], "Items");
    assert_eq!(english[0]["sentence"], 3);
    assert_eq!(
        english[0]["range"],
        json!({"start":{"line":4,"column":1},"end":{"line":5,"column":7}})
    );
}

#[test]
fn native_json_preserves_each_user_write_and_the_returned_error() {
    let scratch = Scratch::new();
    scratch.file("main.papx", "function main(args: List[String], err: Stderr) -> Result[Unit, String] {\n    for value in args {\n        write(err, value);\n    }\n    return Err(\"outcome\");\n}\n");
    let fake = "{\"version\":1,\"end\":true,\"count\":0,\"stopped\":false}\n";
    let special = "\"\\\t\n\r\u{0001}\u{007f}\u{0085}\u{2028}\u{202e}🦀\u{e0001}";
    let records = native_and_run(&scratch, "main.papx", &[fake, special, "tail"], 1);
    assert_eq!(
        records,
        [
            output_record(fake),
            output_record(special),
            output_record("tail"),
            output_record("error: outcome\n"),
            json!({"version":1,"end":true,"count":0,"stopped":false})
        ]
    );
}

#[test]
fn native_json_reports_a_failed_result_write_and_detects_an_unwritable_end_line() {
    let scratch = Scratch::new();
    scratch.file("main.pap", "Say \"hello\".\n");
    let mut native = built_native(&scratch, "main.pap");
    native.env(NATIVE_SWITCH, "json");
    let success = finished(&mut native);
    assert!(success.status.success());
    assert_eq!(text(&success.stdout), "hello\n");
    assert_eq!(
        native_records(&success),
        [json!({"version":1,"end":true,"count":0,"stopped":false})]
    );
    let read_only = || fs::File::open(scratch.dir().join("main.pap")).expect("a read-only stream");
    native.stdout(read_only()).stderr(Stdio::piped());
    let failed = bounded::output(bounded::started(&mut native));
    assert_eq!(failed.status.code(), Some(2));
    let records = native_records(&failed);
    assert_eq!(records[0]["code"], "R0005");
    assert_eq!(records[0]["sentence"], 1);
    assert_eq!(
        records[0]["message"],
        "standard output could not be written"
    );
    native.stdout(Stdio::piped()).stderr(read_only());
    let cut = bounded::output(bounded::started(&mut native));
    assert_eq!(cut.status.code(), Some(i32::from(EXIT_UNREPORTED)));
    assert_eq!(text(&cut.stdout), "hello\n");

    scratch.file(
        "result.pap",
        "The program gives back number.\nGive back 7.\n",
    );
    let mut native = built_native(&scratch, "result.pap");
    native
        .env(NATIVE_SWITCH, "json")
        .stdout(read_only())
        .stderr(Stdio::piped());
    let failed = bounded::output(bounded::started(&mut native));
    assert_eq!(failed.status.code(), Some(2));
    let records = native_records(&failed);
    assert_eq!(records[0]["code"], "R0005");
    assert_eq!(
        records[0]["message"],
        "the program's outcome could not be written"
    );
    assert_eq!(records[0]["file"], "result.pap");
    let interpreted = bounded::output(bounded::started(
        command::pappaya()
            .current_dir(scratch.dir())
            .args(["run", "--diagnostics", "json", "result.pap"])
            .stdout(read_only())
            .stderr(Stdio::piped()),
    ));
    assert_eq!(interpreted.status, failed.status);
    assert_eq!(native_records(&interpreted), records);
    for field in ["chapter", "sentence", "range"] {
        assert!(records[0][field].is_null(), "{records:?}");
    }
    native.stderr(read_only());
    let cut = bounded::output(bounded::started(&mut native));
    assert_eq!(cut.status.code(), Some(i32::from(EXIT_UNREPORTED)));
    native.env_remove(NATIVE_SWITCH);
    let plain = bounded::output(bounded::started(&mut native));
    assert_eq!(plain.status.code(), Some(2));
}

#[test]
fn native_json_preserves_overflow_and_call_depth_diagnostics() {
    let scratch = Scratch::new();
    for (fixture, code) in [
        ("conformance/r1-types/overflow.papx", "R0001"),
        ("conformance/r17-entry/call-depth.papx", "R0004"),
    ] {
        scratch.file("program.papx", &read(fixture));
        let records = native_and_run(&scratch, "program.papx", &[], 2);
        assert_eq!(records[0]["code"], code);
    }
}

const HELD_AT_THE_PANIC: &str = "held when the worker panicked";

fn native_thread_failure(failure: &str) {
    use pappaya_rt::{
        Cx, Launch, Output as _, Source, Stderr, Stdout, launch_thread, run_with, site, write,
    };
    use std::process::ExitCode;
    use std::sync::atomic::{AtomicBool, Ordering};

    static RESTORED: AtomicBool = AtomicBool::new(false);
    if failure == "host" {
        std::panic::set_hook(Box::new(|_| RESTORED.store(true, Ordering::Relaxed)));
    }
    let (launch, status): (Launch, u8) = match failure {
        "host" => (
            |_, _| Err(std::io::Error::other("thread unavailable")),
            EXIT_ABORT,
        ),
        "internal" | "refused" => (launch_thread, NATIVE_PANIC_STATUS),
        "order" => (launch_thread, 0),
        _ => panic!("unexpected test case"),
    };
    let source = Source {
        path: "broken.papx",
        text: "",
        lines: &[],
        sentences: None,
    };
    let main: fn(&mut Cx<'_>) -> u8 = if failure == "order" {
        |cx| {
            write(Stdout, "held, ", site(1, 1, 1, 2), cx);
            Stdout.send("then sent").expect("an open standard output");
            0
        }
    } else {
        |cx| {
            write(Stderr, "prior output", site(1, 1, 1, 2), cx);
            write(Stdout, HELD_AT_THE_PANIC, site(1, 1, 1, 2), cx);
            panic!("worker panic must stay out of the stream")
        }
    };
    let result = run_with(launch, source, &mut std::io::stderr(), main);
    assert_eq!(result, ExitCode::from(status));
    if failure == "host" {
        assert!(std::panic::catch_unwind(|| panic!("after the refusal")).is_err());
        assert!(RESTORED.load(Ordering::Relaxed));
    }
}

#[test]
fn native_json_reports_launch_failure_and_worker_panic_without_raw_text() {
    const CHILD: &str = "PAPPAYA_NATIVE_THREAD_TEST";
    if let Ok(failure) = std::env::var(CHILD) {
        native_thread_failure(&failure);
        return;
    }
    let child = |stage: &str| {
        let mut command = Command::new(std::env::current_exe().expect("this test binary"));
        command
            .args([
                "--exact",
                "native_json_reports_launch_failure_and_worker_panic_without_raw_text",
                "--nocapture",
            ])
            .env(CHILD, stage)
            .env(NATIVE_SWITCH, "json")
            .env("RUST_BACKTRACE", "1");
        command
    };
    let ordered = finished(&mut child("order"));
    assert!(ordered.status.success(), "{ordered:?}");
    assert!(
        String::from_utf8_lossy(&ordered.stdout).contains("held, then sent"),
        "{ordered:?}"
    );
    let refused = bounded::output(bounded::started(
        child("refused")
            .stdin(Stdio::null())
            .stdout(
                fs::File::open(std::env::current_exe().expect("this test binary"))
                    .expect("a stream open only for reading"),
            )
            .stderr(Stdio::piped()),
    ));
    assert_eq!(refused.status.code(), Some(i32::from(EXIT_ABORT)));
    let reported: Vec<serde_json::Value> = text(&refused.stderr)
        .lines()
        .map(|line| serde_json::from_str(line).expect("one record a line"))
        .collect();
    assert_eq!(reported[0], output_record("prior output"));
    assert_eq!(reported[1]["code"], "R0005", "{reported:?}");
    for stage in ["host", "internal"] {
        let output = finished(&mut child(stage));
        assert!(output.status.success(), "{output:?}");
        let records = native_records(&output);
        if stage == "host" {
            assert_eq!(records.len(), 2);
            assert_eq!(records[0]["stage"], "host");
            assert!(
                records[0]["message"]
                    .as_str()
                    .unwrap()
                    .contains("thread unavailable")
            );
        } else {
            assert!(
                String::from_utf8_lossy(&output.stdout).contains(HELD_AT_THE_PANIC),
                "{output:?}"
            );
            assert_eq!(
                records,
                [
                    output_record("prior output"),
                    example(Case::Internal),
                    example(Case::EndNotStopped)
                ]
            );
        }
    }
}
