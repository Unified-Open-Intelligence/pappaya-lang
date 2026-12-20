mod bounded;
mod command;
mod common;
mod executable;
mod refused_programs;
mod root;
mod schema;

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::{Scratch, text};
use pappaya_cli::commands::{EXIT_REJECTED, EXIT_SUCCESS, EXIT_UNREADABLE, EXIT_USAGE};
use pappaya_cli::output::EXIT_UNREPORTED;
use pappaya_english::{MOST_REFUSALS, READING_STOPPED};
use pappaya_interp::EXIT_ABORT;
use pappaya_rust::PROGRAM_CRATE;
use pappaya_rust::build::{CACHE_VARIABLE, RUSTC_VARIABLE, Rustc, Toolchain};
use refused_programs::{ENGLISH_TWICE, STRICT_PROGRAM};
use root::repo_root;
use schema::{Problem, Schema};
use serde_json::{Value, json};

const SCHEMA: &str = "spec/diagnostics-v1.schema.json";
const EXAMPLES: &str = "spec/diagnostics-v1.examples.jsonl";
const FLAG: [&str; 2] = ["--diagnostics", "json"];
const ALLOW_OTHER_RUSTC: &str = "--allow-other-rustc";

const VALID_STRICT: &str = "function main() {}\n";
const VALID_ENGLISH: &str = "Say \"hello\".\n";
const DIVIDES_BY_ZERO: &str = "function divide(a: Int, b: Int) -> Int {\n    let unused = 0;\n    return a / b;\n}\n\nfunction main() {\n    let quotient = divide(1, 0);\n}\n";
const PRINTS_THEN_ABORTS: &str = "function main(out: Stdout, err: Stderr) {\n    print(out, \"a\");\n    print(err, \"noted\");\n    let zero = 0;\n    print(out, to_string(1 / zero));\n}\n";
const PRINTS_ITS_ARGUMENTS: &str = "function main(args: List[String], out: Stdout) {\n    for argument in args {\n        print(out, argument);\n    }\n}\n";
const FAILS_WITH_ERR: &str = "function main() -> Result[Unit, String] {\n    return Err(\"{\\\"version\\\":1,\\\"end\\\":true,\\\"count\\\":0,\\\"stopped\\\":false}\");\n}\n";
const UNKNOWN_NAME: &str = "Let the total be 5.\nTo show:\n1. Say the totl.\n";
const DISPLAYS: &str = "Display \"hello\".\n";
const STEP_WITH_A_NEAR_NAME: &str =
    "Let the total be 5.\nFor each number from 1 to 3:\n1. Say the numbr.\n";
const NUMBER_THEN_WORDS: &str = "Say 1 plus.\n";
const DEEP_NESTING: &str = "spec/english-conformance/e15-deep-nesting.pap";
const WRITES_NO_LINE_END: &str =
    "function main(err: Stderr) {\n    write(err, \"no line end\");\n}\n";
const WRITES_NO_LINE_END_STDERR: &str = concat!(
    r#"{"version":1,"output":"no line end"}"#,
    "\n",
    r#"{"version":1,"end":true,"count":0,"stopped":false}"#,
    "\n"
);
const HELP_REFUSED: &str =
    "help is not written in the versioned format: ask for it without `--diagnostics json`";
const ENGLISH_IN_A_CHAPTER: &str =
    "# Greetings\n\nTo greet:\n1. Say \"a\".\n\nTo greet:\n1. Say \"b\".\n";
const ENGLISH_TITLES_TWICE: &str = "# Greetings\n\nSay \"a\".\n\n# greetings\n\nSay \"b\".\n";
const STAGE_FIRST: &str = "Say the number of items in \"abc\".\nSay the missing.\n";
const STAGE_FIRST_LEGACY: &str = concat!(
    r#"{"refusals":[{"chapter":null,"code":"G0005","col":1,"file":"main.pap","heading":"G0005 (E4) at main.pap, sentence 2 (main.pap:2:1): Say the missing.","line":2,"message":"nothing named `the missing` exists here: a name is made in an earlier sentence","rule":"E4","sentence":"Say the missing.","shapes":[]}]}"#,
    "\n"
);
const MISSING: &str = "Say the missing.\n";
const ACROSS_TWO_FILES: &str = "spec/english-conformance/e15-reading-stops-across-two-files";
const ACROSS_TWO_FILES_LEGACY: &str = concat!(
    r#"{"refusals":[{"chapter":null,"code":"G0005","col":1,"file":"main.pap","heading":"G0005 (E4) at main.pap, sentence 2 (main.pap:2:1): 1. Say the missing.","line":2,"message":"nothing named `the missing` exists here: a name is made in an earlier sentence","rule":"E4","sentence":"1. Say the missing.","shapes":[]}]}"#,
    "\n"
);
const TWO_IN_A_WRITE: &str =
    "spec/english-conformance/e15-two-wrong-kinds-in-a-write-in-column-order.pap";
const OVER_THE_CAP: usize = 60;
const UNDER_THE_CAP: usize = 10;
const ENGLISH_ABORT_MAIN: &str = "Say \"before\".\nShow using 2.\n";
const ENGLISH_ABORT_HELPER: &str = "To show using count (number):\n1. Let the xs be a list of 4.\n2. Say the item at position the count in the\n   xs.\n";

const PRINTS_THEN_ABORTS_STDERR: &str = concat!(
    r#"{"version":1,"output":"noted\n"}"#,
    "\n",
    r#"{"version":1,"stage":"run","severity":"error","message":"division by zero","code":"R0003","rule":"core:R15","file":"prints.papx","range":{"start":{"line":5,"column":26},"end":{"line":5,"column":34}},"chapter":null,"sentence":null,"fix":null}"#,
    "\n",
    r#"{"version":1,"end":true,"count":1,"stopped":false}"#,
    "\n"
);

struct Lines {
    records: Vec<Value>,
    objects: Vec<Value>,
    stopped: bool,
}

impl Lines {
    fn written(&self) -> String {
        self.records
            .iter()
            .filter_map(|record| record["output"].as_str())
            .collect()
    }

    fn stages(&self) -> Vec<&str> {
        self.objects
            .iter()
            .map(|object| object["stage"].as_str().expect("a stage"))
            .collect()
    }
}

fn read(relative: &str) -> String {
    fs::read_to_string(repo_root().join(relative))
        .unwrap_or_else(|error| panic!("{relative}: {error}"))
}

fn schema() -> Schema {
    let root: Value = serde_json::from_str(&read(SCHEMA)).expect("the schema is JSON");
    Schema::new(root).unwrap_or_else(|unreadable| panic!("{unreadable:?}"))
}

fn example(index: usize) -> Value {
    let lines = read(EXAMPLES);
    let line = lines.lines().nth(index).expect("an example line");
    serde_json::from_str(line).expect("an example line is JSON")
}

fn lines_of(output: &Output) -> Lines {
    let lines = lines_maybe_stopped(output);
    assert!(!lines.stopped, "the cap stopped the reading");
    lines
}

fn lines_maybe_stopped(output: &Output) -> Lines {
    let stderr = text(&output.stderr);
    assert!(stderr.ends_with('\n'), "{stderr:?}");
    let schema = schema();
    let lines: Vec<Value> = stderr
        .split_terminator('\n')
        .map(|line| {
            let value: Value =
                serde_json::from_str(line).unwrap_or_else(|error| panic!("{line}: {error}"));
            assert_eq!(schema.problems(&value), Vec::<Problem>::new(), "{line}");
            value
        })
        .collect();
    let (end, records) = lines.split_last().expect("an end line");
    assert_eq!(
        schema.problems_as("end", end),
        Vec::<Problem>::new(),
        "{end}"
    );
    let (outputs, objects): (Vec<&Value>, Vec<&Value>) = records
        .iter()
        .partition(|record| record.get("output").is_some());
    for output in outputs {
        assert_eq!(
            schema.problems_as("output", output),
            Vec::<Problem>::new(),
            "{output}"
        );
    }
    for object in &objects {
        assert_eq!(
            schema.problems_as("diagnostic", object),
            Vec::<Problem>::new(),
            "{object}"
        );
    }
    let objects: Vec<Value> = objects.into_iter().cloned().collect();
    let stopped = end["stopped"]
        .as_bool()
        .expect("the end line's stopped field");
    assert_eq!(
        end,
        &json!({"version": 1, "end": true, "count": objects.len(), "stopped": stopped})
    );
    Lines {
        records: records.to_vec(),
        objects,
        stopped,
    }
}

struct Said {
    code: String,
    file: String,
    sentence: u64,
    message: String,
}

fn said_on_standard_error(stderr: &str) -> (Vec<Said>, bool) {
    let (list, stopped) = match stderr.strip_suffix(&format!("{READING_STOPPED}\n")) {
        Some(list) => (list, true),
        None => (stderr, false),
    };
    let said = list
        .split_terminator("\n\n")
        .map(|block| {
            let mut lines = block.lines();
            let heading = lines.next().expect("a heading");
            let message = lines.next().expect("a message").trim_start();
            let (code, rest) = heading.split_once(' ').expect("a code");
            let (_, place) = rest.split_once(" at ").expect("a place");
            let (file, rest) = place.split_once(", sentence ").expect("a sentence");
            let number = rest.split(' ').next().expect("a number");
            Said {
                code: code.to_string(),
                file: file.to_string(),
                sentence: number.parse().expect("a sentence number"),
                message: message.to_string(),
            }
        })
        .collect();
    (said, stopped)
}

fn list_of_refusals(scratch: &Scratch, command: &str, file: &str) -> (Vec<Said>, bool) {
    let rest = match command {
        "build" => vec![file, "-o", "built"],
        _ => vec![file],
    };
    let text_form = ran(scratch.dir(), &[&[command][..], &rest].concat());
    assert_eq!(status(&text_form), Some(EXIT_REJECTED), "{command} {file}");
    let (said, stopped) = said_on_standard_error(&text(&text_form.stderr));
    let in_lines = ran(scratch.dir(), &with_flag(command, &rest));
    assert_eq!(status(&in_lines), Some(EXIT_REJECTED), "{command} {file}");
    let lines = lines_maybe_stopped(&in_lines);
    assert_eq!(lines.stopped, stopped, "{command} {file}");
    assert_eq!(lines.objects.len(), said.len(), "{command} {file}");
    for (object, said) in lines.objects.iter().zip(&said) {
        assert_eq!(
            (
                &object["code"],
                &object["file"],
                &object["sentence"],
                &object["message"]
            ),
            (
                &json!(said.code),
                &json!(said.file),
                &json!(said.sentence),
                &json!(said.message)
            ),
            "{command} {file}"
        );
    }
    (said, stopped)
}

#[test]
fn every_refusal_is_one_object_in_the_order_of_the_text_list() {
    let scratch = Scratch::new();
    scratch.file("main.pap", STAGE_FIRST);
    scratch.file("over.pap", &MISSING.repeat(OVER_THE_CAP));
    scratch.file("under.pap", &MISSING.repeat(UNDER_THE_CAP));
    for command in ["check", "run", "build"] {
        let (stages, stopped) = list_of_refusals(&scratch, command, "main.pap");
        let listed: Vec<(&str, u64)> = stages
            .iter()
            .map(|said| (said.code.as_str(), said.sentence))
            .collect();
        assert_eq!(listed, [("G0005", 2), ("G0009", 1)], "{command}");
        assert!(!stopped, "{command}");
        let (over, stopped) = list_of_refusals(&scratch, command, "over.pap");
        assert_eq!(over.len(), MOST_REFUSALS, "{command}");
        assert!(over.iter().all(|said| said.code == "G0005"), "{command}");
        assert!(stopped, "{command}");
        let (under, stopped) = list_of_refusals(&scratch, command, "under.pap");
        assert_eq!(under.len(), UNDER_THE_CAP, "{command}");
        assert!(!stopped, "{command}");
    }
    assert!(!scratch.dir().join("built").exists());
}

#[test]
fn a_folder_reaching_the_cap_across_two_files_keeps_the_first_refusal_in_reading_order() {
    let scratch = Scratch::new();
    for file in ["main.pap", "helpers.pap"] {
        scratch.file(
            &format!("folder/{file}"),
            &read(&format!("{ACROSS_TWO_FILES}/{file}")),
        );
    }
    for command in ["check", "run", "build"] {
        let (said, stopped) = list_of_refusals(&scratch, command, "folder");
        assert_eq!(said.len(), MOST_REFUSALS, "{command}");
        assert!(stopped, "{command}");
        assert_eq!((said[0].file.as_str(), said[0].sentence), ("main.pap", 2));
        let helpers: Vec<u64> = said[1..]
            .iter()
            .map(|said| {
                assert_eq!(said.file, "helpers.pap", "{command}");
                said.sentence
            })
            .collect();
        assert_eq!(
            helpers,
            (1..u64::try_from(MOST_REFUSALS).expect("a count")).collect::<Vec<_>>()
        );
    }
    let legacy = ran(scratch.dir(), &["check", "--json", "folder"]);
    assert_eq!(status(&legacy), Some(EXIT_REJECTED));
    assert_eq!(text(&legacy.stdout), ACROSS_TWO_FILES_LEGACY);
}

#[test]
fn two_refusals_in_one_sentence_blame_their_own_words_in_column_order() {
    let scratch = Scratch::new();
    scratch.file("write.pap", &read(TWO_IN_A_WRITE));
    let (said, _) = list_of_refusals(&scratch, "check", "write.pap");
    let messages: Vec<&str> = said.iter().map(|said| said.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "only a list has items, and this is a number",
            "only a text has characters, and this is a number"
        ]
    );
    let lines = lines_of(&ran(scratch.dir(), &with_flag("check", &["write.pap"])));
    let ranges: Vec<&Value> = lines
        .objects
        .iter()
        .map(|object| &object["range"])
        .collect();
    assert_eq!(
        ranges,
        [
            &json!({"start": {"line": 1, "column": 7}, "end": {"line": 1, "column": 31}}),
            &json!({"start": {"line": 1, "column": 44}, "end": {"line": 1, "column": 73}})
        ]
    );
}

#[test]
fn check_json_keeps_the_first_refusal_alone_byte_for_byte() {
    let scratch = Scratch::new();
    scratch.file("main.pap", STAGE_FIRST);
    let legacy = ran(scratch.dir(), &["check", "--json", "main.pap"]);
    assert_eq!(status(&legacy), Some(EXIT_REJECTED));
    assert_eq!(text(&legacy.stdout), STAGE_FIRST_LEGACY);
    assert_eq!(text(&legacy.stderr), "");
}

fn pappaya_in(folder: &Path, args: &[&str]) -> Command {
    let mut pappaya = command::pappaya();
    pappaya
        .current_dir(folder)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    pappaya
}

fn ran(folder: &Path, args: &[&str]) -> Output {
    bounded::output(bounded::started(&mut pappaya_in(folder, args)))
}

fn with_flag<'a>(command: &'a str, rest: &[&'a str]) -> Vec<&'a str> {
    [&[command][..], &FLAG, rest].concat()
}

fn status(output: &Output) -> Option<u8> {
    output
        .status
        .code()
        .and_then(|code| u8::try_from(code).ok())
}

fn cache() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache")
}

#[test]
fn a_program_with_nothing_to_report_writes_the_end_line_alone() {
    let scratch = Scratch::new();
    scratch.file("valid.papx", VALID_STRICT);
    scratch.file("valid.pap", VALID_ENGLISH);
    for file in ["valid.papx", "valid.pap"] {
        let checked = ran(scratch.dir(), &with_flag("check", &[file]));
        assert_eq!(status(&checked), Some(EXIT_SUCCESS), "{file}");
        assert_eq!(text(&checked.stdout), "", "{file}");
        assert_eq!(lines_of(&checked).records, Vec::<Value>::new(), "{file}");
    }
    let said = ran(scratch.dir(), &with_flag("run", &["valid.pap"]));
    assert_eq!(status(&said), Some(EXIT_SUCCESS));
    assert_eq!(text(&said.stdout), "hello\n");
    assert_eq!(lines_of(&said).records, Vec::<Value>::new());
}

#[test]
fn a_refused_strict_program_gives_each_diagnostic_in_source_order_with_its_fix() {
    let scratch = Scratch::new();
    scratch.file("program.papx", STRICT_PROGRAM);
    for command in ["check", "run", "build"] {
        let refused = ran(scratch.dir(), &with_flag(command, &["program.papx"]));
        assert_eq!(status(&refused), Some(EXIT_REJECTED), "{command}");
        assert_eq!(text(&refused.stdout), "", "{command}");
        let lines = lines_of(&refused);
        assert_eq!(lines.objects.len(), 2, "{command}");
        assert_eq!(lines.objects[0], example(0), "{command}");
        let second = &lines.objects[1];
        assert_eq!(
            (
                &second["stage"],
                &second["code"],
                &second["rule"],
                &second["fix"]
            ),
            (
                &json!("check"),
                &json!("E0111"),
                &json!("core:R8"),
                &Value::Null
            ),
            "{command}"
        );
        assert_eq!(
            second["range"],
            json!({"start": {"line": 4, "column": 8}, "end": {"line": 4, "column": 9}})
        );
    }
    assert!(!scratch.dir().join("program").exists());
}

#[test]
fn a_strict_file_that_does_not_parse_gives_one_parse_object() {
    let scratch = Scratch::new();
    scratch.file("broken.papx", "function main() {\n    let x = ;\n}\n");
    let refused = ran(scratch.dir(), &with_flag("check", &["broken.papx"]));
    assert_eq!(status(&refused), Some(EXIT_REJECTED));
    let lines = lines_of(&refused);
    assert_eq!(lines.stages(), ["parse"]);
    assert_eq!(
        (&lines.objects[0]["code"], &lines.objects[0]["rule"]),
        (&json!("P0001"), &json!("core:S2"))
    );
}

#[test]
fn a_refused_english_program_gives_its_refusal_with_chapter_and_sentence() {
    let scratch = Scratch::new();
    scratch.file("main.pap", ENGLISH_TWICE);
    scratch.file("chapter/main.pap", ENGLISH_IN_A_CHAPTER);
    scratch.file("titles.pap", ENGLISH_TITLES_TWICE);
    for command in ["check", "run", "build"] {
        let refused = ran(scratch.dir(), &with_flag(command, &["main.pap"]));
        assert_eq!(status(&refused), Some(EXIT_REJECTED), "{command}");
        assert_eq!(lines_of(&refused).objects, [example(1)], "{command}");
    }
    let in_a_chapter = ran(scratch.dir(), &with_flag("check", &["chapter"]));
    assert_eq!(status(&in_a_chapter), Some(EXIT_REJECTED));
    let object = &lines_of(&in_a_chapter).objects[0];
    assert_eq!(
        (
            &object["code"],
            &object["rule"],
            &object["file"],
            &object["chapter"],
            &object["sentence"],
            &object["fix"]
        ),
        (
            &json!("G0006"),
            &json!("english:E4"),
            &json!("main.pap"),
            &json!("Greetings"),
            &json!(3),
            &Value::Null
        )
    );
    assert_eq!(
        object["range"],
        json!({"start": {"line": 6, "column": 1}, "end": {"line": 6, "column": 10}})
    );
    let titles = ran(scratch.dir(), &with_flag("check", &["titles.pap"]));
    let heading = &lines_of(&titles).objects[0];
    assert_eq!(
        (&heading["code"], &heading["chapter"], &heading["sentence"]),
        (&json!("G0006"), &json!("greetings"), &Value::Null)
    );
    assert_eq!(
        heading["range"],
        json!({"start": {"line": 5, "column": 1}, "end": {"line": 5, "column": 12}})
    );
}

#[test]
fn a_refusal_blames_the_words_at_fault_and_keeps_its_core_code() {
    let scratch = Scratch::new();
    scratch.file("main.pap", UNKNOWN_NAME);
    let nesting = read(DEEP_NESTING);
    scratch.file("nesting.pap", &nesting);
    let unknown = ran(scratch.dir(), &with_flag("check", &["main.pap"]));
    assert_eq!(status(&unknown), Some(EXIT_REJECTED));
    let mut expected = example(2);
    expected["fix"] = Value::Null;
    assert_eq!(lines_of(&unknown).objects, [expected]);
    let nested = ran(scratch.dir(), &with_flag("check", &["nesting.pap"]));
    assert_eq!(status(&nested), Some(EXIT_REJECTED));
    let object = &lines_of(&nested).objects[0];
    assert_eq!(
        (&object["code"], &object["rule"], &object["sentence"]),
        (&json!("P0008"), &json!("core:S3"), &json!(1))
    );
    assert_eq!(
        object["range"],
        json!({"start": {"line": 1, "column": 672}, "end": {"line": 1, "column": 676}})
    );
    let blamed: String = nesting.chars().skip(671).take(4).collect();
    assert_eq!(blamed, "plus");
}

fn fix_of(scratch: &Scratch, file: &str) -> Value {
    let refused = ran(scratch.dir(), &with_flag("check", &[file]));
    assert_eq!(status(&refused), Some(EXIT_REJECTED), "{file}");
    lines_of(&refused).objects[0]["fix"].clone()
}

#[test]
fn a_fix_is_one_edit_over_the_refused_sentence_after_its_step_number() {
    let scratch = Scratch::new();
    scratch.file("display.pap", DISPLAYS);
    scratch.file("step.pap", STEP_WITH_A_NEAR_NAME);
    scratch.file("number.pap", NUMBER_THEN_WORDS);
    assert_eq!(
        fix_of(&scratch, "display.pap"),
        json!({"message": "Say \"hello\".", "edits": [{"range": {"start": {"line": 1, "column": 1}, "end": {"line": 1, "column": 17}}, "replacement": "Say \"hello\"."}]})
    );
    assert_eq!(
        fix_of(&scratch, "step.pap"),
        json!({"message": "Say the number.", "edits": [{"range": {"start": {"line": 3, "column": 4}, "end": {"line": 3, "column": 18}}, "replacement": "Say the number."}]})
    );
    assert_eq!(fix_of(&scratch, "number.pap"), Value::Null);
    let shape = example(2)["fix"].clone();
    let edits = shape["edits"].as_array().expect("the example's edits");
    assert_eq!(
        (edits.len(), &edits[0]["replacement"]),
        (1, &shape["message"])
    );
}

#[test]
fn run_stops_at_a_division_by_zero_with_one_run_object() {
    let scratch = Scratch::new();
    scratch.file("abort.papx", DIVIDES_BY_ZERO);
    let stopped = ran(scratch.dir(), &with_flag("run", &["abort.papx"]));
    assert_eq!(status(&stopped), Some(EXIT_ABORT));
    assert_eq!(lines_of(&stopped).objects, [example(4)]);
}

#[test]
fn an_english_run_stops_at_the_sentence_that_wrote_the_code() {
    let scratch = Scratch::new();
    scratch.file("deep/app/main.pap", ENGLISH_ABORT_MAIN);
    scratch.file("deep/app/helper.pap", ENGLISH_ABORT_HELPER);
    let stopped = ran(scratch.dir(), &with_flag("run", &["deep/app"]));
    assert_eq!(status(&stopped), Some(EXIT_ABORT));
    assert_eq!(text(&stopped.stdout), "before\n");
    let lines = lines_of(&stopped);
    let object = &lines.objects[0];
    assert_eq!(lines.stages(), ["run"]);
    assert_eq!(
        (
            &object["code"],
            &object["rule"],
            &object["file"],
            &object["chapter"],
            &object["sentence"]
        ),
        (
            &json!("R0002"),
            &json!("core:R15"),
            &json!("helper.pap"),
            &Value::Null,
            &json!(3)
        )
    );
    assert_eq!(
        object["range"],
        json!({"start": {"line": 3, "column": 1}, "end": {"line": 4, "column": 7}})
    );
}

#[test]
fn a_program_that_prints_then_aborts_keeps_its_output_apart_from_the_lines() {
    let scratch = Scratch::new();
    scratch.file("prints.papx", PRINTS_THEN_ABORTS);
    let stopped = ran(scratch.dir(), &with_flag("run", &["prints.papx"]));
    assert_eq!(status(&stopped), Some(EXIT_ABORT));
    assert_eq!(text(&stopped.stdout), "a\n");
    assert_eq!(text(&stopped.stderr), PRINTS_THEN_ABORTS_STDERR);
    assert_eq!(lines_of(&stopped).written(), "noted\n");
}

#[test]
fn a_write_with_no_line_end_is_one_record_and_ends_no_line() {
    let scratch = Scratch::new();
    scratch.file("partial.papx", WRITES_NO_LINE_END);
    let written = ran(scratch.dir(), &with_flag("run", &["partial.papx"]));
    assert_eq!(status(&written), Some(EXIT_SUCCESS));
    assert_eq!(text(&written.stdout), "");
    assert_eq!(text(&written.stderr), WRITES_NO_LINE_END_STDERR);
    assert_eq!(lines_of(&written).records, [example(10)]);
    let plain = ran(scratch.dir(), &["run", "partial.papx"]);
    assert_eq!(text(&plain.stderr), "no line end");
}

#[test]
fn the_program_standard_error_is_carried_in_output_records() {
    let scratch = Scratch::new();
    scratch.file("fails.papx", FAILS_WITH_ERR);
    let failed = ran(scratch.dir(), &with_flag("run", &["fails.papx"]));
    let plain = ran(scratch.dir(), &["run", "fails.papx"]);
    assert_eq!(status(&failed), status(&plain));
    let lines = lines_of(&failed);
    assert_eq!(lines.objects, Vec::<Value>::new());
    assert_eq!(lines.records.len(), 1);
    assert_eq!(lines.written(), text(&plain.stderr));
}

#[test]
fn run_passes_the_flag_after_the_file_to_the_program() {
    let scratch = Scratch::new();
    scratch.file("x.papx", PRINTS_ITS_ARGUMENTS);
    let plain = ran(scratch.dir(), &["run", "x.papx", "--diagnostics", "json"]);
    assert_eq!(
        (status(&plain), text(&plain.stdout), text(&plain.stderr)),
        (
            Some(EXIT_SUCCESS),
            "--diagnostics\njson\n".to_string(),
            String::new()
        )
    );
    let both = ran(
        scratch.dir(),
        &with_flag("run", &["x.papx", "--diagnostics", "json"]),
    );
    assert_eq!(status(&both), Some(EXIT_SUCCESS));
    assert_eq!(text(&both.stdout), "--diagnostics\njson\n");
    assert_eq!(lines_of(&both).records, Vec::<Value>::new());
    let joined = ran(
        scratch.dir(),
        &["run", "--diagnostics=json", "--", "x.papx", "-h"],
    );
    assert_eq!(text(&joined.stdout), "-h\n");
    assert_eq!(lines_of(&joined).records, Vec::<Value>::new());
}

#[test]
fn a_command_line_holding_the_flag_writes_its_usage_errors_in_the_format() {
    let scratch = Scratch::new();
    scratch.file("valid.papx", VALID_STRICT);
    scratch.file("notes.txt", "");
    for (args, wanted, file) in [
        (
            vec!["check", "--json", "--diagnostics", "json", "valid.papx"],
            EXIT_USAGE,
            Value::Null,
        ),
        (
            with_flag("check", &["--unknown", "valid.papx"]),
            EXIT_USAGE,
            Value::Null,
        ),
        (with_flag("run", &[]), EXIT_USAGE, Value::Null),
        (
            with_flag("build", &["valid.papx", "-o"]),
            EXIT_USAGE,
            Value::Null,
        ),
        (
            with_flag("check", &["notes.txt"]),
            EXIT_USAGE,
            json!("notes.txt"),
        ),
        (
            with_flag("run", &["missing.papx"]),
            EXIT_UNREADABLE,
            json!("missing.papx"),
        ),
        (
            with_flag("build", &["missing.pap"]),
            EXIT_UNREADABLE,
            json!("missing.pap"),
        ),
    ] {
        let refused = ran(scratch.dir(), &args);
        assert_eq!(status(&refused), Some(wanted), "{args:?}");
        assert_eq!(text(&refused.stdout), "", "{args:?}");
        let lines = lines_of(&refused);
        assert_eq!(lines.stages(), ["usage"], "{args:?}");
        assert_eq!(lines.objects[0]["file"], file, "{args:?}");
    }
    let other_form = ran(
        scratch.dir(),
        &["check", "--diagnostics", "xml", "valid.papx"],
    );
    assert_eq!(status(&other_form), Some(EXIT_USAGE));
    assert!(
        text(&other_form.stderr).starts_with("error: "),
        "{}",
        text(&other_form.stderr)
    );
}

fn usage(message: &str) -> Value {
    json!({"version": 1, "stage": "usage", "severity": "error", "message": message, "code": null, "rule": null, "file": null, "range": null, "chapter": null, "sentence": null, "fix": null})
}

#[test]
fn help_asked_with_the_flag_is_one_usage_object() {
    let scratch = Scratch::new();
    for args in [
        vec!["check", "--diagnostics", "json", "--help"],
        vec!["build", "--diagnostics=json", "--help"],
        vec!["run", "--diagnostics", "json", "--help"],
        vec!["run", "--diagnostics", "json", "-h"],
    ] {
        let refused = ran(scratch.dir(), &args);
        assert_eq!(status(&refused), Some(EXIT_USAGE), "{args:?}");
        assert_eq!(text(&refused.stdout), "", "{args:?}");
        assert_eq!(
            lines_of(&refused).objects,
            [usage(HELP_REFUSED)],
            "{args:?}"
        );
    }
    for command in ["check", "run", "build"] {
        let help = ran(scratch.dir(), &[command, "--help"]);
        assert_eq!(status(&help), Some(EXIT_SUCCESS), "{command}");
        assert!(
            text(&help.stdout).contains("--diagnostics <FORM>"),
            "{command}"
        );
        assert_eq!(text(&help.stderr), "", "{command}");
    }
    let escaped = ran(scratch.dir(), &with_flag("run", &["--", "--help"]));
    assert_eq!(status(&escaped), Some(EXIT_UNREADABLE));
    assert_eq!(lines_of(&escaped).objects[0]["file"], json!("--help"));
}

#[test]
fn an_argument_holding_a_blank_line_keeps_every_character_in_the_message() {
    let scratch = Scratch::new();
    scratch.file("valid.papx", VALID_STRICT);
    let refused = ran(
        scratch.dir(),
        &with_flag("check", &["--bad\n\nflag", "valid.papx"]),
    );
    assert_eq!(status(&refused), Some(EXIT_USAGE));
    assert_eq!(text(&refused.stdout), "");
    let lines = lines_of(&refused);
    assert_eq!(lines.stages(), ["usage"]);
    let message = lines.objects[0]["message"].as_str().expect("a message");
    assert!(message.contains("'--bad\n\nflag'"), "{message:?}");
}

#[test]
fn a_build_names_the_path_it_refuses() {
    let scratch = Scratch::new();
    scratch.file("valid.papx", VALID_STRICT);
    scratch.file("folder/kept.txt", "");
    for (output, wanted, stage) in [("valid.papx", EXIT_USAGE, "usage"), ("folder", 74, "build")] {
        let mut build = pappaya_in(
            scratch.dir(),
            &with_flag("build", &["valid.papx", "-o", output]),
        );
        build.env(CACHE_VARIABLE, cache());
        let refused = bounded::output(bounded::started(&mut build));
        assert_eq!(status(&refused), Some(wanted), "{output}");
        let lines = lines_of(&refused);
        assert_eq!(lines.stages(), [stage], "{output}");
        assert_eq!(lines.objects[0]["file"], json!(output), "{output}");
    }
}

#[cfg(unix)]
#[test]
fn sysroot_and_linker_failures_are_toolchain_probes_in_both_languages() {
    let scratch = Scratch::new();
    scratch.file("valid.papx", VALID_STRICT);
    scratch.file("valid.pap", VALID_ENGLISH);
    let real = Toolchain::find(Rustc::Pinned, &scratch.dir().join("valid.papx"))
        .expect("the pinned rustc");
    fs::create_dir_all(scratch.dir().join("empty")).expect("a folder with no linker");
    let broken = scratch.dir().join("tools/rustc");
    executable::write(
        &broken,
        &format!(
            "#!/bin/sh\nif [ \"$*\" = '--print sysroot' ]; then echo 'sysroot unavailable' >&2; exit 1; fi\nexec '{}' \"$@\"\n",
            real.rustc_path().display()
        ),
    );
    executable::write(
        &scratch.dir().join("broken/cc"),
        "#!/bin/sh\nprintf 'linker version unavailable\\nsecond line\\n' >&2\nexit 1\n",
    );
    for input in ["valid.papx", "valid.pap"] {
        for (rustc, folder, expected) in [
            (broken.as_path(), "empty", "sysroot unavailable"),
            (real.rustc_path(), "empty", "cannot find cc"),
            (real.rustc_path(), "broken", "linker version unavailable"),
        ] {
            let mut build = pappaya_in(
                scratch.dir(),
                &with_flag("build", &[input, "-o", "built", ALLOW_OTHER_RUSTC]),
            );
            build
                .env(CACHE_VARIABLE, cache())
                .env(RUSTC_VARIABLE, rustc)
                .env("PATH", scratch.dir().join(folder));
            let refused = bounded::output(bounded::started(&mut build));
            assert_eq!(status(&refused), Some(74), "{}", text(&refused.stderr));
            assert!(refused.stdout.is_empty());
            let lines = lines_of(&refused);
            assert_eq!(lines.stages(), ["toolchain"], "{input} {folder}");
            let object = &lines.objects[0];
            assert_eq!(object["file"], Value::Null);
            assert_eq!(object["code"], Value::Null);
            assert!(
                object["message"].as_str().unwrap().contains(expected),
                "{object}"
            );
            assert!(!scratch.dir().join("built").exists());
        }
    }
}

#[cfg(unix)]
fn refusing_rustc(scratch: &Scratch) -> PathBuf {
    let real = Toolchain::find(Rustc::Pinned, &scratch.dir().join("valid.papx"))
        .expect("the pinned rustc");
    let stub = scratch.dir().join("tools/rustc");
    executable::write(
        &stub,
        &format!(
            "#!/bin/sh\ncase \" $* \" in\n*\" --crate-name {PROGRAM_CRATE} \"*) echo refused >&2; exit 1 ;;\nesac\nexec '{}' \"$@\"\n",
            real.rustc_path().display()
        ),
    );
    stub
}

#[cfg(unix)]
#[test]
fn a_build_that_rustc_cannot_run_or_refuses_is_one_toolchain_object() {
    let scratch = Scratch::new();
    scratch.file("valid.papx", VALID_STRICT);
    let stub = refusing_rustc(&scratch);
    for (rustc, wanted) in [(scratch.dir().join("no-such-rustc"), 69), (stub, 70)] {
        let mut build = pappaya_in(
            scratch.dir(),
            &with_flag("build", &["valid.papx", "-o", "built", ALLOW_OTHER_RUSTC]),
        );
        build
            .env(CACHE_VARIABLE, cache())
            .env(RUSTC_VARIABLE, &rustc);
        let refused = bounded::output(bounded::started(&mut build));
        assert_eq!(status(&refused), Some(wanted), "{}", text(&refused.stderr));
        assert_eq!(lines_of(&refused).stages(), ["toolchain"]);
        assert!(!scratch.dir().join("built").exists());
    }
}

#[cfg(unix)]
#[test]
fn a_built_program_writes_the_end_line_alone_and_no_announcement() {
    let scratch = Scratch::new();
    scratch.file("valid.papx", VALID_STRICT);
    let real = Toolchain::find(Rustc::Pinned, &scratch.dir().join("valid.papx"))
        .expect("the pinned rustc");
    let mut build = pappaya_in(
        scratch.dir(),
        &with_flag("build", &["valid.papx", "-o", "built", ALLOW_OTHER_RUSTC]),
    );
    build
        .env(CACHE_VARIABLE, cache())
        .env(RUSTC_VARIABLE, real.rustc_path());
    let built = bounded::output(bounded::started(&mut build));
    assert_eq!(
        status(&built),
        Some(EXIT_SUCCESS),
        "{}",
        text(&built.stderr)
    );
    assert_eq!(lines_of(&built).records, Vec::<Value>::new());
    assert!(scratch.dir().join("built").exists());
}

fn with_stderr(folder: &Path, args: &[&str], stderr: Stdio) -> (Option<u8>, String) {
    let streams = Scratch::new();
    let stdout_file = streams.dir().join("stdout.txt");
    let mut command = pappaya_in(folder, args);
    command
        .stdout(File::create(&stdout_file).expect("a file for standard output"))
        .stderr(stderr);
    let finished = bounded::output(bounded::started(&mut command));
    let stdout = fs::read_to_string(&stdout_file).expect("standard output");
    (status(&finished), stdout)
}

#[cfg(unix)]
#[test]
fn a_pipe_whose_reader_has_gone_is_74_unless_the_program_ran() {
    let scratch = Scratch::new();
    scratch.file("program.papx", STRICT_PROGRAM);
    scratch.file("prints.papx", PRINTS_THEN_ABORTS);
    let closed_pipe = || {
        let (reader, writer) = std::io::pipe().expect("a pipe");
        drop(reader);
        Stdio::from(writer)
    };
    assert_eq!(
        with_stderr(
            scratch.dir(),
            &with_flag("check", &["program.papx"]),
            closed_pipe()
        ),
        (Some(EXIT_UNREPORTED), String::new())
    );
    assert_eq!(
        with_stderr(
            scratch.dir(),
            &with_flag("run", &["prints.papx"]),
            closed_pipe()
        ),
        (Some(EXIT_ABORT), "a\n".to_string())
    );
}

fn with_unwritable_stderr(folder: &Path, args: &[&str]) -> (Option<u8>, String) {
    let streams = Scratch::new();
    let stderr_file = streams.file("stderr.txt", "");
    let read_only = File::open(&stderr_file).expect("a read-only standard error");
    with_stderr(folder, args, Stdio::from(read_only))
}

#[test]
fn lines_that_cannot_be_written_exit_74_unless_the_program_ran() {
    let scratch = Scratch::new();
    scratch.file("program.papx", STRICT_PROGRAM);
    scratch.file("valid.papx", VALID_STRICT);
    scratch.file("prints.papx", PRINTS_THEN_ABORTS);
    scratch.file("x.papx", PRINTS_ITS_ARGUMENTS);
    for file in ["program.papx", "valid.papx"] {
        assert_eq!(
            with_unwritable_stderr(scratch.dir(), &with_flag("check", &[file])),
            (Some(EXIT_UNREPORTED), String::new()),
            "{file}"
        );
    }
    assert_eq!(
        with_unwritable_stderr(scratch.dir(), &with_flag("run", &["program.papx"])),
        (Some(EXIT_UNREPORTED), String::new())
    );
    assert_eq!(
        with_unwritable_stderr(scratch.dir(), &with_flag("run", &["prints.papx"])),
        (Some(EXIT_ABORT), "a\n".to_string())
    );
    assert_eq!(
        with_unwritable_stderr(scratch.dir(), &with_flag("run", &["x.papx", "one"])),
        (Some(EXIT_SUCCESS), "one\n".to_string())
    );
}
