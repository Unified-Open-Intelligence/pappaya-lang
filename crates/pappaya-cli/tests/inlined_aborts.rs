mod command;
mod common;
mod feed;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::{Scratch, text};
use pappaya_rust::build::CACHE_VARIABLE;

const READ_NUMBERS: &str = "function read_numbers(input: Stdin) -> Result[List[Int], IoError] {
    var numbers: List[Int] = [];
    var reading = true;
    while reading {
        match read_line(input)? {
            Some(line) => {
                match parse_int(line) {
                    Some(number) => {
                        push(inout numbers, number);
                    }
                    None => {
                        push(inout numbers, 0);
                    }
                }
            }
            None => {
                reading = false;
            }
        }
    }
    return Ok(numbers);
}
";
const PAST_THE_END_MAIN: &str = "
function main(input: Stdin) -> Result[Int, IoError] {
    let numbers = read_numbers(input)?;
    var sum = 0;
    var index = 0;
    while index <= len(numbers) {
        sum = sum + numbers[index];
        index = index + 1;
    }
    return Ok(sum);
}
";
const FOLD_MAIN: &str = "
function main(input: Stdin) -> Result[Int, IoError] {
    let numbers = read_numbers(input)?;
    var total = numbers[0];
    var index = 1;
    while index < len(numbers) {
        total = total OPERATOR numbers[index];
        index = index + 1;
    }
    return Ok(total);
}
";
const OVERFLOWS: [(&str, &str); 4] = [
    ("+", "9223372036854775806\n1\n1\n"),
    ("-", "-9223372036854775807\n1\n1\n"),
    ("*", "4611686018427387904\n1\n2\n"),
    ("/", "-9223372036854775808\n1\n-1\n"),
];
const PROGRAM: &str = "program.papx";
const ENGLISH_LIST_READ: &str = "bench/programs/list-read.pap";
const ENGLISH_COPY: &str = "list-read.pap";
const ENGLISH_ADDING_SENTENCE: &str =
    "Add the item at position the index in the numbers to the sum.";
const ABORTED: i32 = 2;
const OVERFLOW: &str = "R0001";
const NO_ITEM: &str = "R0002";
const NO_ITEM_MESSAGE: &str = "index 3 is outside a List of 3 item(s)";

#[derive(Debug, PartialEq, Eq)]
struct Place {
    code: String,
    line: usize,
    col: usize,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn shared_runtime_cache() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache")
}

fn fed(mut command: Command, input: &str) -> Output {
    let child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program starts");
    feed::output(child, input.as_bytes())
}

fn built(folder: &Path, program: &str) -> PathBuf {
    let binary = folder.join("program");
    let output = command::pappaya()
        .current_dir(folder)
        .env(CACHE_VARIABLE, shared_runtime_cache())
        .args(["build", program, "-o"])
        .arg(&binary)
        .stdin(Stdio::null())
        .output()
        .expect("pappaya build starts");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    binary
}

fn interpreted(folder: &Path, program: &str, input: &str) -> Output {
    let mut command = command::pappaya();
    command.current_dir(folder).args(["run", program]);
    fed(command, input)
}

fn native(folder: &Path, binary: &Path, input: &str) -> Output {
    let mut command = Command::new(binary);
    command.current_dir(folder);
    fed(command, input)
}

fn number(part: &str) -> usize {
    part.parse()
        .unwrap_or_else(|_| panic!("{part:?} is not a number"))
}

fn strict_place(first_line: &str, program: &str) -> Place {
    let rest = first_line
        .strip_prefix(&format!("{program}:"))
        .unwrap_or_else(|| panic!("{first_line:?} does not start with {program}:"));
    let (line, rest) = rest.split_once(':').expect("a line");
    let (col, rest) = rest.split_once(": ").expect("a column");
    let code = rest.split_whitespace().next().expect("a code");
    Place {
        code: code.to_string(),
        line: number(line),
        col: number(col),
    }
}

fn english_place(first_line: &str, program: &str) -> Place {
    let code = first_line.split_whitespace().next().expect("a code");
    let opened = format!("({program}:");
    let (_, rest) = first_line
        .split_once(&opened)
        .unwrap_or_else(|| panic!("{first_line:?} names no place in {program}"));
    let (place, _) = rest.split_once(')').expect("a closed place");
    let (line, col) = place.split_once(':').expect("a line and a column");
    Place {
        code: code.to_string(),
        line: number(line),
        col: number(col),
    }
}

fn first_line(output: &Output) -> String {
    text(&output.stderr)
        .lines()
        .next()
        .expect("a report")
        .to_string()
}

fn run_and_built(folder: &Path, program: &str, input: &str) -> [Output; 2] {
    let binary = built(folder, program);
    let run = interpreted(folder, program, input);
    let built = native(folder, &binary, input);
    for output in [&run, &built] {
        assert_eq!(
            output.status.code(),
            Some(ABORTED),
            "{}",
            text(&output.stderr)
        );
        assert_eq!(text(&output.stdout), "");
    }
    assert_eq!(text(&built.stderr), text(&run.stderr));
    [run, built]
}

fn place_of(text: &str, line_holding: &str, col_of: &str) -> (usize, usize) {
    let (index, line) = text
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains(line_holding))
        .unwrap_or_else(|| panic!("no line holds {line_holding:?}"));
    let col = line.rfind(col_of).expect("the column's text") + 1;
    (index + 1, col)
}

fn written(scratch: &Scratch, main: &str) -> String {
    let program = format!("{READ_NUMBERS}{main}");
    scratch.file(PROGRAM, &program);
    program
}

#[test]
fn an_index_past_the_end_aborts_with_r0002_at_its_place_built_as_run() {
    let scratch = Scratch::new();
    let program = written(&scratch, PAST_THE_END_MAIN);
    let (line, col) = place_of(&program, "sum = sum + numbers[index];", "index]");
    for output in run_and_built(scratch.dir(), PROGRAM, "1\n2\n3\n") {
        let first = first_line(&output);
        assert_eq!(
            strict_place(&first, PROGRAM),
            Place {
                code: NO_ITEM.to_string(),
                line,
                col
            }
        );
        assert!(first.ends_with(NO_ITEM_MESSAGE), "{first}");
    }
}

#[test]
fn an_overflow_on_each_operator_in_a_loop_aborts_with_r0001_at_its_place_built_as_run() {
    for (operator, input) in OVERFLOWS {
        let scratch = Scratch::new();
        let program = written(&scratch, &FOLD_MAIN.replace("OPERATOR", operator));
        let (line, col) = place_of(&program, "total = total ", "total");
        for output in run_and_built(scratch.dir(), PROGRAM, input) {
            assert_eq!(
                strict_place(&first_line(&output), PROGRAM),
                Place {
                    code: OVERFLOW.to_string(),
                    line,
                    col
                },
                "{operator}"
            );
        }
    }
}

#[test]
fn an_overflow_in_the_english_list_read_aborts_with_r0001_at_its_sentence_built_as_run() {
    let scratch = Scratch::new();
    let english = fs::read_to_string(repo_root().join(ENGLISH_LIST_READ)).expect("list-read.pap");
    fs::write(scratch.dir().join(ENGLISH_COPY), &english).expect("the English is copied");
    let (line, _) = place_of(&english, ENGLISH_ADDING_SENTENCE, ENGLISH_ADDING_SENTENCE);
    for output in run_and_built(scratch.dir(), ENGLISH_COPY, "9223372036854775807\n1\n") {
        assert_eq!(
            english_place(&first_line(&output), ENGLISH_COPY),
            Place {
                code: OVERFLOW.to_string(),
                line,
                col: 1
            }
        );
    }
}
