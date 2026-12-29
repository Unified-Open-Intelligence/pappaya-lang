mod bounded;
#[cfg(unix)]
mod digest;
mod executable;
mod feed;

use pappaya_bench::expected::{check_output, input_text};
use pappaya_bench::generate::{program_of_lines, program_of_locals};
use pappaya_bench::host::Host;
use pappaya_bench::judge::{BATCHES, Observation, Rejection, Verdict};
use pappaya_bench::row::{
    Cache, FIELDS, FixedTiming, Input, LineText, Program, Row, Unit, rows_in,
};
use pappaya_bench::runner::{Bench, Record, settle};
use pappaya_cli::conformance::Workspace;
use pappaya_english::{SourceFile, same_program};
use pappaya_rust::build::{
    BINARY_FLAGS, CACHE_VARIABLE, CODEGEN, EDITION, LINT_CAP, Rustc, Toolchain, quiet_rustc,
};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const PROGRAM_CHECK_LINES: u64 = 12;
const INPUT_PAST_EVERY_PIPE_BUFFER: usize = 4 << 20;
const FLAT_HYPERFINE: &str = r#"#!/bin/sh
export=""
runs=0
while [ $# -gt 0 ]; do
    case "$1" in
        --export-json) export=$2; shift 2 ;;
        --runs) runs=$2; shift 2 ;;
        *) shift ;;
    esac
done
echo timed >> "$(dirname "$0")/timed.log"
measurements=""
i=0
while [ $i -lt $runs ]; do
    [ -n "$measurements" ] && measurements="$measurements,"
    measurements="$measurements{\"time_wall_clock\": {\"value\": 0.01, \"unit\": \"second\"}, \"exit_code\": 0}"
    i=$((i + 1))
done
printf '{"results": [{"measurements": [%s], "summary": {"time_wall_clock": {"count": %s, "stddev": 0.0, "median": 0.01, "min": 0.01, "max": 0.01}}}]}' "$measurements" "$runs" > "$export"
"#;
const RUST_TWINS_FOLDER: &str = "bench/rust-twins";
const MILLION: (&str, &str) = ("native/print-million", "print-million.rs");
const RUST_TWINS: [(&str, &str); 3] = [
    ("native/list-read", "list-read.rs"),
    ("native/call", "call.rs"),
    ("native/print", "print.rs"),
];
const LINES_PARSE_INT_REFUSES: &str = "+5\n7\n-3\nx\n-\n\n";
const SUM_OF_SEVEN_AND_MINUS_THREE_1000_TIMES: i64 = 4000;
const LINES_STOPPED_BY_PLUS_FIVE: &str = "3\n+5\n7\n";
const STOPPED_AT_A_REFUSED_LINE: i64 = -1;
const ROW_FOLDERS: [&str; 5] = ["native", "run", "check", "build", "size"];
const NATIVE_TWINS: [&str; 8] = [
    "hello",
    "loop",
    "fib32",
    "csv-total-sales",
    "list-read",
    "call",
    "add",
    "print",
];
const PRINTED_BY_MILLISECOND_TWINS: [(&str, &str); 4] = [
    ("hello", "hello, world\n"),
    ("loop", "59999997\n"),
    ("fib32", "2178309\n"),
    ("csv-total-sales", "17300\n"),
];
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn rows() -> Vec<Row> {
    rows_in(&repo_root().join("bench/rows")).expect("every row file parses")
}

fn probes() -> Vec<Row> {
    rows_in(&repo_root().join("bench/probes")).expect("every probe row parses")
}

fn probe(name: &str) -> Row {
    probes()
        .into_iter()
        .find(|row| row.name == name)
        .unwrap_or_else(|| panic!("a probe named {name}"))
}

fn pappaya_in(folder: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_pappaya"));
    command.current_dir(folder);
    command
}

fn piped(command: &mut Command, stdin: Stdio) -> &mut Command {
    command
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
}

fn pappaya(args: &[&str], input: &str) -> Output {
    let child = piped(pappaya_in(&repo_root()).args(args), Stdio::piped())
        .spawn()
        .expect("pappaya starts");
    feed::output(child, input.as_bytes())
}

fn program_file(row: &Row) -> &str {
    match &row.program {
        Program::File(path) => path,
        other => panic!("{} runs {other:?}, not a file", row.name),
    }
}

fn line_text(row: &Row) -> &LineText {
    match &row.input {
        Input::Lines { text, .. } => text,
        other => panic!("{} reads {other:?}, not lines", row.name),
    }
}

fn line_input(row: &Row, lines: u64) -> String {
    input_text(line_text(row), lines)
}

fn interpreted_output_check(row: &Row, lines: u64) -> Result<(), String> {
    let output = pappaya(&["run", program_file(row)], &line_input(row, lines));
    output_check(row, lines, &output)
}

fn output_check(row: &Row, lines: u64, output: &Output) -> Result<(), String> {
    if output.status.code() != Some(row.status) {
        return Err(format!(
            "for {lines} lines it exited with {:?}, not {}: {}",
            output.status.code(),
            row.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let check = row.check.expect("an operation row has a check");
    check_output(
        &check,
        line_text(row),
        lines,
        &String::from_utf8_lossy(&output.stdout),
    )
}

struct FlatTimer {
    folder: PathBuf,
}

struct Quiet(Host);

impl Bench for Quiet {
    fn load(&mut self) -> f64 {
        0.5
    }

    fn measure(&mut self, row: &Row) -> Result<Observation, String> {
        self.0.measure(row)
    }

    fn pause(&mut self) {}
}

impl FlatTimer {
    fn new(name: &str) -> FlatTimer {
        let folder =
            std::env::temp_dir().join(format!("pappaya-cli-bench-{}-{name}", std::process::id()));
        if folder.exists() {
            fs::remove_dir_all(&folder).expect("an old folder is removed");
        }
        fs::create_dir_all(&folder).expect("a folder");
        executable::write(&folder.join("hyperfine"), FLAT_HYPERFINE);
        FlatTimer { folder }
    }

    fn settle(&self, row: &Row) -> Record {
        let pappaya = PathBuf::from(env!("CARGO_BIN_EXE_pappaya"));
        let host = Host::new(
            &repo_root(),
            &pappaya,
            &pappaya.with_file_name("pappaya-bench"),
            &self.folder,
        )
        .expect("a host")
        .with_hyperfine(&self.folder.join("hyperfine"));
        settle(row, &mut Quiet(host))
    }

    fn timed(&self) -> usize {
        fs::read_to_string(self.folder.join("timed.log"))
            .map(|log| log.lines().count())
            .unwrap_or(0)
    }
}

impl Drop for FlatTimer {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn every_row_names_files_that_exist() {
    for row in rows().iter().chain(&probes()) {
        if let Program::File(path) = &row.program {
            assert!(repo_root().join(path).is_file(), "{}: {path}", row.name);
        }
        if let Input::File(path) = &row.input {
            assert!(repo_root().join(path).is_file(), "{}: {path}", row.name);
        }
    }
}

#[cfg(unix)]
#[test]
fn every_input_file_has_the_sha256_its_row_names() {
    let mut named = 0;
    for row in rows().iter().chain(&probes()) {
        if let (Input::File(path), Some(wanted)) = (&row.input, &row.input_sha256) {
            assert_eq!(
                &digest::sha256(&repo_root().join(path)),
                wanted,
                "{}",
                row.name
            );
            named += 1;
        }
    }
    assert!(named >= 1, "no row names the SHA-256 of its input");
}

const INDEX_SUM_SIZES: [u64; 4] = [4_000, 8_000, 16_000, 32_000];
const LARGE_SALES: &str = "bench/inputs/sales-2.5mb.csv";

#[test]
fn the_index_sum_row_times_the_index_sum_program_at_four_sizes_that_each_print_their_sum() {
    let row = &rows_by_name()["run/index-sum"];
    assert_eq!(
        row.program,
        Program::File("bench/programs/index-sum.papx".to_string())
    );
    assert_eq!(row.sizes, INDEX_SUM_SIZES);
    assert_eq!(
        (&row.input, row.unit, row.bar),
        (&Input::None, Unit::Times, Some(2.5))
    );
    assert_eq!(row.command.join(" "), "pappaya run {program} {size}");
    for size in INDEX_SUM_SIZES {
        let run = pappaya(
            &["run", "bench/programs/index-sum.papx", &size.to_string()],
            "",
        );
        assert_eq!(
            run.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&run.stdout),
            format!("{}\n", size * (size + 1) / 2)
        );
    }
}

#[test]
fn the_csv_total_row_totals_two_and_a_half_megabytes_of_sales_with_a_one_second_bar() {
    let row = &rows_by_name()["run/csv-total"];
    assert_eq!(
        row.program,
        Program::File("examples/csv-total.papx".to_string())
    );
    assert_eq!(row.input, Input::File(LARGE_SALES.to_string()));
    assert!(row.input_sha256.is_some());
    assert_eq!(row.command.join(" "), "pappaya run {program} {input} cents");
    assert_eq!((row.unit, row.bar), (Unit::Milliseconds, Some(1000.0)));
    assert_eq!(
        row.timing,
        Some(FixedTiming {
            warmups: 3,
            runs: 10
        })
    );
    let size = fs::metadata(repo_root().join(LARGE_SALES))
        .expect("the input")
        .len();
    assert!((2_500_000..2_600_000).contains(&size), "{size} bytes");
    let run = pappaya(
        &["run", "examples/csv-total.papx", LARGE_SALES, "cents"],
        "",
    );
    assert_eq!(
        run.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), "744969550\n");
}

#[test]
fn the_first_slice_rows_are_there_with_their_units() {
    let found: BTreeMap<String, Unit> =
        rows().into_iter().map(|row| (row.name, row.unit)).collect();
    let ms = Unit::Milliseconds;
    let ns = Unit::NanosecondsPerOperation;
    let bytes = Unit::Bytes;
    let required = [
        ("native/hello", ms),
        ("native/loop", ms),
        ("native/fib32", ms),
        ("native/csv-total-sales", ms),
        ("native/list-read", ns),
        ("native/call", ns),
        ("native/add", ns),
        ("native/print", ns),
        ("run/hello", ms),
        ("run/loop", ms),
        ("run/fib32", ms),
        ("run/csv-total-sales", ms),
        ("run/hello-pap", ms),
        ("run/two-thousand-lines", ms),
        ("check/hello-pap", ms),
        ("check/two-thousand-lines", ms),
        ("check/hundred-thousand-lines", ms),
        ("check/english-nesting", Unit::Times),
        ("build/hello-cold", ms),
        ("build/hello-warm", ms),
        ("build/loop-cold", ms),
        ("build/loop-warm", ms),
        ("build/fib32-cold", ms),
        ("build/fib32-warm", ms),
        ("build/csv-total-cold", ms),
        ("build/csv-total-warm", ms),
        ("build/two-thousand-lines-warm", ms),
        ("build/two-thousand-lines-emit", ms),
        ("size/hello", bytes),
        ("size/loop", bytes),
        ("size/fib32", bytes),
        ("size/csv-total", bytes),
        ("size/two-thousand-lines", bytes),
    ];
    for (name, unit) in required {
        assert_eq!(found.get(name), Some(&unit), "{name}");
    }
    for name in found.keys() {
        let folder = name.split('/').next().expect("a folder");
        assert!(ROW_FOLDERS.contains(&folder), "{name}");
    }
}

#[test]
fn the_deep_type_rows_build_their_program_warm_in_milliseconds_under_their_bars() {
    let found = rows_by_name();
    for (name, program, bar) in [
        (
            "build/deep-list-200-warm",
            "bench/programs/deep-list-200.papx",
            5000.0,
        ),
        (
            "build/mixed-chain-1000-warm",
            "bench/programs/mixed-chain-1000.papx",
            25000.0,
        ),
    ] {
        let expected = Row {
            bar: Some(bar),
            ..build_row(name, program, Cache::Warm)
        };
        assert_eq!(found.get(name), Some(&expected), "{name}");
    }
}

fn build_row(name: &str, program: &str, cache: Cache) -> Row {
    Row {
        name: name.to_string(),
        program: Program::File(program.to_string()),
        input: Input::None,
        input_sha256: None,
        sizes: Vec::new(),
        timing: None,
        command: ["pappaya", "build", "{program}", "-o", "{work}/program"]
            .map(str::to_string)
            .to_vec(),
        unit: Unit::Milliseconds,
        cache,
        operations_per_line: None,
        check: None,
        status: 0,
        environment: Vec::new(),
        bar: None,
    }
}

fn rows_by_name() -> BTreeMap<String, Row> {
    rows()
        .into_iter()
        .map(|row| (row.name.clone(), row))
        .collect()
}

fn stem(program: &str) -> String {
    Path::new(program)
        .file_stem()
        .expect("a program file")
        .to_string_lossy()
        .into_owned()
}

fn english_program(strict: &Row) -> String {
    format!("bench/programs/{}.pap", stem(program_file(strict)))
}

fn english_rows(found: &BTreeMap<String, Row>) -> Vec<&Row> {
    NATIVE_TWINS
        .iter()
        .map(|twin| &found[&format!("native/{twin}-pap")])
        .collect()
}

#[test]
fn each_english_native_row_is_its_strict_twin_row_with_the_english_program() {
    let found = rows_by_name();
    for twin in NATIVE_TWINS {
        let strict = &found[&format!("native/{twin}")];
        let expected = Row {
            name: format!("native/{twin}-pap"),
            program: Program::File(english_program(strict)),
            ..strict.clone()
        };
        assert_eq!(found.get(&expected.name), Some(&expected), "{twin}");
    }
}

#[test]
fn each_english_program_has_a_cold_and_a_warm_build_row() {
    let found = rows_by_name();
    for twin in NATIVE_TWINS {
        let program = english_program(&found[&format!("native/{twin}")]);
        for (cache, word) in [(Cache::Cold, "cold"), (Cache::Warm, "warm")] {
            let name = format!("build/{}-pap-{word}", stem(&program));
            let expected = build_row(&name, &program, cache);
            assert_eq!(found.get(&name), Some(&expected), "{name}");
        }
    }
}

#[test]
fn each_english_program_maps_to_the_strict_code_of_its_twin() {
    let found = rows_by_name();
    for twin in NATIVE_TWINS {
        let strict = program_file(&found[&format!("native/{twin}")]);
        let english = english_program(&found[&format!("native/{twin}")]);
        let source = SourceFile {
            name: format!("{}.pap", stem(&english)),
            text: bench_text(&english),
        };
        let mapped = pappaya_english::read(&[source])
            .unwrap_or_else(|refusal| panic!("{english}: {refusal}"));
        let parsed = pappaya_syntax::parse(&bench_text(strict))
            .unwrap_or_else(|diagnostic| panic!("{strict}: {diagnostic:?}"));
        assert!(
            same_program(&mapped, &parsed),
            "{english} maps to other strict code than {strict}"
        );
    }
}

fn shared_runtime_cache() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache")
}

fn bounded_output(command: &mut Command, stdin: Stdio) -> Output {
    bounded::output(bounded::started(piped(command, stdin)))
}

fn built(program: &str, folder: &Path) -> PathBuf {
    let binary = folder.join(stem(program));
    let output = bounded_output(
        pappaya_in(folder)
            .env(CACHE_VARIABLE, shared_runtime_cache())
            .arg("build")
            .arg(repo_root().join(program))
            .arg("-o")
            .arg(&binary),
        Stdio::null(),
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "pappaya build {program}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    binary
}

fn row_command(row: &Row, binary: &Path, folder: &Path) -> Command {
    let mut words = row.command.iter().map(|word| match word.as_str() {
        "{binary}" => binary.as_os_str().to_owned(),
        "{input}" => match &row.input {
            Input::File(path) => repo_root().join(path).into_os_string(),
            other => panic!("{} names {{input}} but reads {other:?}", row.name),
        },
        other => OsString::from(other),
    });
    let mut command = Command::new(words.next().expect("a command word"));
    command.args(words).current_dir(folder);
    command
}

#[test]
fn each_built_english_operation_program_prints_its_check_value_for_n_and_2n() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a folder of its own");
    let folder = workspace.folder();
    let found = rows_by_name();
    for row in english_rows(&found)
        .into_iter()
        .filter(|row| row.unit == Unit::NanosecondsPerOperation)
    {
        let binary = built(program_file(row), folder);
        for lines in [PROGRAM_CHECK_LINES, PROGRAM_CHECK_LINES * 2] {
            let input = folder.join(format!("{}-{lines}-lines", stem(program_file(row))));
            fs::write(&input, line_input(row, lines)).expect("the input is written");
            let output = bounded_output(
                &mut row_command(row, &binary, folder),
                Stdio::from(fs::File::open(&input).expect("the input opens")),
            );
            assert_eq!(output_check(row, lines, &output), Ok(()), "{}", row.name);
        }
    }
}

fn rust_twin(file: &str, folder: &Path) -> PathBuf {
    let source = repo_root().join(RUST_TWINS_FOLDER).join(file);
    let toolchain = Toolchain::find(Rustc::Pinned, &source).expect("the pinned rustc");
    let binary = folder.join(format!("{}-rust", stem(file)));
    let output = bounded_output(
        quiet_rustc(toolchain.rustc_path().as_os_str())
            .current_dir(folder)
            .args(["--edition", EDITION])
            .args(CODEGEN)
            .args(LINT_CAP)
            .args(BINARY_FLAGS)
            .arg("-o")
            .arg(&binary)
            .arg(&source),
        Stdio::null(),
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "rustc {file}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    binary
}

#[test]
fn every_rust_twin_is_named_with_its_row() {
    let on_disk: BTreeSet<String> = fs::read_dir(repo_root().join(RUST_TWINS_FOLDER))
        .expect("the twins folder reads")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.ends_with(".rs"))
        .collect();
    let named: BTreeSet<String> = RUST_TWINS
        .iter()
        .chain([&MILLION])
        .map(|(_, file)| (*file).to_string())
        .collect();
    assert_eq!(on_disk, named);
}

#[test]
fn each_rust_twin_built_with_the_build_flags_prints_its_rows_check_value_for_n_and_2n() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a folder of its own");
    let folder = workspace.folder();
    let found = rows_by_name();
    for (name, file) in RUST_TWINS {
        let row = &found[name];
        let binary = rust_twin(file, folder);
        for lines in [PROGRAM_CHECK_LINES, PROGRAM_CHECK_LINES * 2] {
            let input = folder.join(format!("{}-rust-{lines}-lines", stem(file)));
            fs::write(&input, line_input(row, lines)).expect("the input is written");
            let output = bounded_output(
                &mut row_command(row, &binary, folder),
                Stdio::from(fs::File::open(&input).expect("the input opens")),
            );
            assert_eq!(output_check(row, lines, &output), Ok(()), "{file}");
        }
    }
}

#[test]
fn the_print_only_row_and_its_rust_twin_write_every_number_once() {
    use std::fmt::Write;

    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a folder of its own");
    let folder = workspace.folder();
    let found = rows_by_name();
    let (name, file) = MILLION;
    let row = &found[name];
    assert_eq!(row.unit, Unit::Milliseconds);
    assert_eq!(row.input, Input::None);
    assert_eq!(row.command, ["{binary}"]);
    assert_eq!(
        row.timing,
        Some(FixedTiming {
            warmups: 3,
            runs: 10
        })
    );
    let mut expected = String::new();
    for n in 1..=1_000_000 {
        writeln!(expected, "{n}").unwrap();
    }
    for binary in [built(program_file(row), folder), rust_twin(file, folder)] {
        let output = bounded_output(&mut row_command(row, &binary, folder), Stdio::null());
        assert_eq!(output.status.code(), Some(0), "{}", binary.display());
        assert!(output.stderr.is_empty(), "{}", binary.display());
        assert_eq!(output.stdout.len(), expected.len(), "{}", binary.display());
        assert!(output.stdout == expected.as_bytes(), "{}", binary.display());
    }
}

#[test]
fn printing_an_integer_evaluates_its_argument_once_and_preserves_both_streams() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a folder of its own");
    let folder = workspace.folder();
    let program_file = folder.join("integers.papx");
    fs::write(
        &program_file,
        r#"function bump(inout n: Int) -> Int {
    n = n + 1;
    return n;
}
function main(out: Stdout, err: Stderr) -> Int {
    var n = 0;
    print(out, to_string(bump(inout n)));
    print(err, to_string(n));
    print(out, to_string(-9223372036854775808));
    print(out, to_string(9223372036854775807));
    return n;
}
"#,
    )
    .unwrap();
    let source = program_file.to_str().unwrap();
    let binary = built(source, folder);
    let native = bounded_output(Command::new(binary).current_dir(folder), Stdio::null());
    for result in [native, pappaya(&["run", source], "")] {
        assert_eq!(result.status.code(), Some(0), "{result:?}");
        assert_eq!(
            result.stdout,
            b"1\n-9223372036854775808\n9223372036854775807\n1\n"
        );
        assert_eq!(result.stderr, b"1\n");
    }
}

fn printed_sum(output: &Output) -> Result<i64, String> {
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let printed = String::from_utf8_lossy(&output.stdout);
    printed
        .trim_end()
        .parse()
        .map_err(|error| format!("{printed:?}: {error}"))
}

#[test]
fn the_list_read_twin_reads_lines_as_parse_int_does_and_sums_the_same() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a folder of its own");
    let folder = workspace.folder();
    let row = &rows_by_name()["native/list-read"];
    let interpreted = pappaya(&["run", program_file(row)], LINES_PARSE_INT_REFUSES);
    let input = folder.join("lines-parse-int-refuses");
    fs::write(&input, LINES_PARSE_INT_REFUSES).expect("the input is written");
    let twin = bounded_output(
        &mut Command::new(rust_twin("list-read.rs", folder)),
        Stdio::from(fs::File::open(&input).expect("the input opens")),
    );
    assert_eq!(
        printed_sum(&interpreted),
        Ok(SUM_OF_SEVEN_AND_MINUS_THREE_1000_TIMES)
    );
    assert_eq!(
        printed_sum(&twin),
        Ok(SUM_OF_SEVEN_AND_MINUS_THREE_1000_TIMES)
    );
}

#[test]
fn the_call_twin_stops_at_a_line_parse_int_refuses_as_the_program_does() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a folder of its own");
    let folder = workspace.folder();
    let row = &rows_by_name()["native/call"];
    let interpreted = pappaya(&["run", program_file(row)], LINES_STOPPED_BY_PLUS_FIVE);
    let input = folder.join("lines-stopped-by-plus-five");
    fs::write(&input, LINES_STOPPED_BY_PLUS_FIVE).expect("the input is written");
    let twin = bounded_output(
        &mut Command::new(rust_twin("call.rs", folder)),
        Stdio::from(fs::File::open(&input).expect("the input opens")),
    );
    assert_eq!(printed_sum(&interpreted), Ok(STOPPED_AT_A_REFUSED_LINE));
    assert_eq!(printed_sum(&twin), Ok(STOPPED_AT_A_REFUSED_LINE));
}

fn echo_before_next_read(command: &mut Command) {
    use std::io::{Read, Write};

    let mut child = bounded::started(piped(command, Stdio::piped()));
    let mut input = child.stdin.take().expect("a pipe for the numbers");
    let mut output = child.stdout.take().expect("a pipe for the echoes");
    let exchange = std::thread::spawn(move || {
        for line in ["007\n", "-3\n"] {
            input.write_all(line.as_bytes()).expect("a number is sent");
            let mut echo = vec![0; line.len()];
            output.read_exact(&mut echo).expect("the echo arrives");
            assert_eq!(echo, line.as_bytes());
        }
        drop(input);
        let mut sum = Vec::new();
        output.read_to_end(&mut sum).expect("the final sum");
        sum
    });
    let result = bounded::output(child);
    assert_eq!(result.status.code(), Some(0), "{command:?} {result:?}");
    assert!(result.stderr.is_empty(), "{command:?} {result:?}");
    assert_eq!(exchange.join().expect("both echoes"), b"4\n", "{command:?}");
}

#[test]
fn the_print_twin_echoes_each_line_before_parsing_it_and_stops_at_the_first_refusal() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a folder of its own");
    let folder = workspace.folder();
    let source = program_file(&rows_by_name()["native/print"]).to_owned();
    let native = built(&source, folder);
    let twin = rust_twin("print.rs", folder);
    echo_before_next_read(pappaya_in(&repo_root()).args(["run", &source]));
    echo_before_next_read(Command::new(&native).current_dir(folder));
    echo_before_next_read(Command::new(&twin).current_dir(folder));
    let input = folder.join("numbers");
    for (text, expected) in [
        ("", "0\n"),
        ("007\r\n-3\n2", "007\n-3\n2\n6\n"),
        ("3\n+5\n7\n", "3\n+5\n-1\n"),
        ("007\n+5", "007\n+5\n-1\n"),
        ("\n7\n", "\n-1\n"),
        ("9223372036854775808\n", "9223372036854775808\n-1\n"),
    ] {
        fs::write(&input, text).expect("the input is written");
        let run = |path: &Path| {
            bounded_output(
                Command::new(path).current_dir(folder),
                Stdio::from(fs::File::open(&input).expect("the input opens")),
            )
        };
        for (engine, result) in [
            ("interpreter", pappaya(&["run", &source], text)),
            ("native", run(&native)),
            ("Rust", run(&twin)),
        ] {
            assert_eq!(result.status.code(), Some(0), "{engine} {text:?}");
            assert!(result.stderr.is_empty(), "{engine} {text:?}");
            assert_eq!(result.stdout, expected.as_bytes(), "{engine} {text:?}");
        }
    }
}

#[test]
fn each_built_english_millisecond_program_prints_its_expected_output() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a folder of its own");
    let folder = workspace.folder();
    let found = rows_by_name();
    let timed_whole: Vec<&str> = english_rows(&found)
        .into_iter()
        .filter(|row| row.unit == Unit::Milliseconds)
        .map(|row| {
            row.name
                .strip_prefix("native/")
                .and_then(|name| name.strip_suffix("-pap"))
                .expect("a native English row")
        })
        .collect();
    assert_eq!(
        timed_whole,
        PRINTED_BY_MILLISECOND_TWINS.map(|(twin, _)| twin).to_vec()
    );
    for (twin, printed) in PRINTED_BY_MILLISECOND_TWINS {
        let row = &found[&format!("native/{twin}-pap")];
        let binary = built(program_file(row), folder);
        let output = bounded_output(&mut row_command(row, &binary, folder), Stdio::null());
        assert_eq!(output.status.code(), Some(row.status), "{twin}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), printed, "{twin}");
        assert!(output.stderr.is_empty(), "{twin}");
    }
}

#[test]
fn the_two_thousand_line_program_is_what_its_generator_makes() {
    let program = "bench/programs/two-thousand-lines.papx";
    let checked_in = fs::read_to_string(repo_root().join(program)).expect("the program");
    assert_eq!(Ok(checked_in.clone()), program_of_lines(2000));
    assert_eq!(checked_in.lines().count(), 2000);
    let run = pappaya(&["run", program], "");
    assert_eq!(run.status.code(), Some(0), "{run:?}");
}

fn checked_from_a_scratch_folder(program: &str, name: &str) -> Output {
    let folder = std::env::temp_dir().join(format!(
        "pappaya-cli-bench-checked-{}-{name}",
        std::process::id()
    ));
    if folder.exists() {
        fs::remove_dir_all(&folder).expect("an old folder is removed");
    }
    fs::create_dir_all(&folder).expect("a folder");
    fs::write(folder.join("program.papx"), program).expect("the program is written");
    let output = piped(
        pappaya_in(&folder).args(["check", "program.papx"]),
        Stdio::null(),
    )
    .output()
    .expect("pappaya runs");
    fs::remove_dir_all(&folder).expect("the folder is removed");
    output
}

#[test]
fn the_locals_rows_check_generated_programs_whose_locals_are_each_declared_then_read_once() {
    let found = rows_by_name();
    for (name, count, bar) in [
        ("check/locals-100000", 100_000, 200.0),
        ("check/locals-200000", 200_000, 500.0),
    ] {
        let row = &found[name];
        assert_eq!(row.program, Program::Locals { count }, "{name}");
        assert_eq!(row.command, ["pappaya", "check", "{program}"], "{name}");
        assert_eq!(row.unit, Unit::Milliseconds, "{name}");
        assert_eq!(
            row.timing,
            Some(FixedTiming {
                warmups: 3,
                runs: 10
            }),
            "{name}"
        );
        assert_eq!(row.bar, Some(bar), "{name}");
        let program = program_of_locals(count);
        let lines: Vec<&str> = program.lines().collect();
        assert_eq!(lines.len(), 2 * count + 2, "{name}");
        assert_eq!(lines[0], "function main() {");
        assert_eq!(lines[2 * count + 1], "}");
        let (declared, read) = lines[1..=2 * count].split_at(count);
        for (n, (declaration, reading)) in declared.iter().zip(read).enumerate() {
            assert_eq!(*declaration, format!("    let v{n} = 0;"), "{name}");
            assert_eq!(*reading, format!("    v{n};"), "{name}");
        }
        let output = checked_from_a_scratch_folder(&program, &format!("locals-{count}"));
        assert_eq!(output.status.code(), Some(0), "{name}: {output:?}");
        assert!(
            output.stdout.is_empty() && output.stderr.is_empty(),
            "{output:?}"
        );
    }
}

fn bench_files() -> BTreeSet<String> {
    rows()
        .into_iter()
        .chain(probes())
        .filter_map(|row| match row.program {
            Program::File(path) => Some(path),
            _ => None,
        })
        .collect()
}

#[cfg(unix)]
#[test]
fn the_development_holdout_keeps_its_bytes_and_stays_out_of_rows_and_probes() {
    let frozen = [
        (
            "examples/initials.pap",
            "d3b273757148b330e28b1e3bf7647fdc459d54d8a59d3c05eb981f586d5d053f",
        ),
        (
            "examples/reverse-words.pap",
            "51039daf78f10b8794f798901d04ae29bf168bf97e207732861b6eafc538792f",
        ),
        (
            "examples/times-table.pap",
            "9a602208c7cc63ba053a9ed98a1febb4bb3e91214848890c64e050485f127e29",
        ),
        (
            "examples/word-count.papx",
            "8a8c54ceb9e81431d1d7919874909b6c01d4c3ba378b91a04309c74841632210",
        ),
    ];
    let used: BTreeMap<_, _> = bench_files()
        .into_iter()
        .map(|path| (bench_text(&path), path))
        .collect();
    assert!(used.contains_key(&bench_text("examples/csv-total.papx")));
    for (path, expected) in frozen {
        assert_eq!(digest::sha256(&repo_root().join(path)), expected, "{path}");
        if let Some(other) = used.get(&bench_text(path)) {
            panic!("{path} is already used as {other}");
        }
    }
}

#[test]
fn the_development_holdout_prints_its_expected_answers() {
    let input = "red blue\n  two   words \n".repeat(1000);
    let table: String = (1..=10).map(|i| format!("7 x {i} = {}\n", 7 * i)).collect();
    for (path, args, stdin, stdout) in [
        (
            "examples/initials.pap",
            &["Ada", "", "Lovelace"][..],
            "",
            "AL\n".to_owned(),
        ),
        ("examples/times-table.pap", &["7"][..], "", table),
        (
            "examples/reverse-words.pap",
            &[][..],
            input.as_str(),
            "blue red\nwords two\n".repeat(1000),
        ),
        (
            "examples/word-count.papx",
            &[][..],
            input.as_str(),
            "lines: 2000\nwords: 4000\n".to_owned(),
        ),
    ] {
        let mut command = vec!["run", path];
        command.extend_from_slice(args);
        let output = pappaya(&command, stdin);
        assert!(output.status.success(), "{path}: {output:?}");
        assert!(output.stderr.is_empty(), "{path}: {:?}", output.stderr);
        assert_eq!(String::from_utf8(output.stdout).unwrap(), stdout, "{path}");
    }
}

fn clone_calls(rust: &str) -> usize {
    use ra_ap_rustc_lexer::{FrontmatterAllowed, TokenKind, tokenize};

    let mut at = 0;
    let mut last = [""; 4];
    let mut calls = 0;
    for token in tokenize(rust, FrontmatterAllowed::No) {
        let end = at + token.len as usize;
        let text = &rust[at..end];
        at = end;
        if matches!(
            token.kind,
            TokenKind::Whitespace | TokenKind::LineComment { .. } | TokenKind::BlockComment { .. }
        ) {
            continue;
        }
        last.rotate_left(1);
        last[3] = text;
        if last == [".", "clone", "(", ")"] {
            calls += 1;
        }
    }
    calls
}

#[test]
fn clone_calls_count_calls_but_skip_lookalikes_in_rust() {
    assert_eq!(clone_calls("a.clone().clone( )"), 2);
    assert_eq!(
        emitted_clones("literal.pap", r#"Say ".clone()"."#.to_owned()),
        Some(0)
    );
    assert_eq!(clone_calls(r#"f(".clone()", a.clone_from(b), clone())"#), 0);
}

fn emitted_clones(path: &str, source: String) -> Option<usize> {
    use pappaya_cli::report::{excerpt, shown};
    use pappaya_rust::{Reported, lower, lower_reported};

    let name = pappaya_cli::commands::logical_name(path);
    let emitted = if path.ends_with(".pap") {
        let file = SourceFile {
            name: name.clone(),
            text: source,
        };
        let strict = pappaya_english::check_all(&[file]).ok()?.in_strict_code();
        lower_reported(
            &strict.program,
            &name,
            Reported::AtSentences {
                origins: &strict.origins,
                shown,
            },
        )
    } else {
        let tree = pappaya_syntax::parse(&source).unwrap_or_else(|e| panic!("{path}: {e:?}"));
        let checked = pappaya_check::check(&tree).unwrap_or_else(|e| panic!("{path}: {e:?}"));
        lower(&checked, &name, &source, excerpt)
    };
    Some(clone_calls(&emitted.rust))
}

#[test]
fn every_bench_program_emits_its_exact_number_of_clone_calls() {
    std::thread::Builder::new()
        .stack_size(pappaya_fixtures::MAIN_THREAD_STACK)
        .spawn(check_bench_clone_counts)
        .expect("a thread with the CLI's stack size")
        .join()
        .unwrap_or_else(|failure| std::panic::resume_unwind(failure));
}

fn check_bench_clone_counts() {
    use pappaya_bench::generate::nested_negatives;

    let mut found = BTreeMap::new();
    let mut record = |path: String, source: String| {
        found
            .entry(path)
            .or_insert_with_key(|path| emitted_clones(path, source));
    };
    for row in rows().into_iter().chain(probes()) {
        match row.program {
            Program::File(path) => record(path.clone(), bench_text(&path)),
            Program::Generated { lines } => {
                record(
                    format!("{lines}-lines.papx"),
                    program_of_lines(lines).unwrap(),
                );
            }
            Program::Locals { count } => {
                record(format!("{count}-locals.papx"), program_of_locals(count))
            }
            Program::Nested { shallow, deep } => {
                for depth in [shallow, deep] {
                    record(format!("{depth}-negatives.pap"), nested_negatives(depth));
                }
            }
        }
    }
    let expected = [
        ("100000-lines.papx", Some(0)),
        ("100000-locals.papx", Some(0)),
        ("200-negatives.pap", None),
        ("200000-locals.papx", Some(0)),
        ("800-negatives.pap", None),
        ("bench/probes/bounded-work.papx", Some(0)),
        ("bench/probes/fixed-value.papx", Some(0)),
        ("bench/probes/wrong-sum.papx", Some(0)),
        ("bench/programs/add.pap", Some(0)),
        ("bench/programs/add.papx", Some(0)),
        ("bench/programs/balanced-joins-256.pap", Some(0)),
        ("bench/programs/balanced-joins-800.pap", None),
        ("bench/programs/call.pap", Some(0)),
        ("bench/programs/call.papx", Some(0)),
        ("bench/programs/csv-total.pap", Some(2)),
        ("bench/programs/deep-list-200.papx", Some(0)),
        ("bench/programs/fib32.pap", Some(0)),
        ("bench/programs/fib32.papx", Some(0)),
        ("bench/programs/hello.pap", Some(0)),
        ("bench/programs/hello.papx", Some(0)),
        ("bench/programs/index-sum.papx", Some(0)),
        ("bench/programs/list-read.pap", Some(0)),
        ("bench/programs/list-read.papx", Some(0)),
        ("bench/programs/loop.pap", Some(0)),
        ("bench/programs/loop.papx", Some(0)),
        ("bench/programs/mixed-chain-1000.papx", Some(0)),
        ("bench/programs/print-million.papx", Some(0)),
        ("bench/programs/print.pap", Some(0)),
        ("bench/programs/print.papx", Some(0)),
        ("bench/programs/two-thousand-lines.papx", Some(0)),
        ("crates/pappaya-cli/tests/chapter-one/sum.pap", Some(0)),
        ("examples/csv-total.papx", Some(2)),
    ];
    for (path, calls) in expected {
        assert_eq!(found.remove(path), Some(calls), "{path}");
    }
    assert!(found.is_empty(), "missing clone counts for {found:?}");
}

#[test]
fn every_bench_program_checks_clean_unless_its_check_row_expects_a_refusal() {
    let refused: BTreeMap<String, i32> = rows()
        .iter()
        .filter(|row| row.name.starts_with("check/") && row.status != 0)
        .filter_map(|row| match &row.program {
            Program::File(path) => Some((path.clone(), row.status)),
            _ => None,
        })
        .collect();
    let named_files = bench_files();
    for folder in ["bench/programs", "bench/probes"] {
        for entry in fs::read_dir(repo_root().join(folder)).expect("a folder") {
            let file = entry.expect("an entry").path();
            let program = file.extension().is_some_and(|e| e == "papx" || e == "pap");
            if program {
                let shown = file.strip_prefix(repo_root()).unwrap_or(&file);
                let named = shown.to_string_lossy();
                assert!(named_files.contains(named.as_ref()), "no row uses {named}");
                let output = pappaya(&["check", &named], "");
                let status = refused.get(named.as_ref()).copied().unwrap_or(0);
                assert_eq!(output.status.code(), Some(status), "{output:?}");
                assert!(output.stdout.is_empty());
                assert_eq!(output.stderr.is_empty(), status == 0, "{output:?}");
            }
        }
    }
}

#[test]
fn each_operation_program_prints_its_check_value_for_n_and_2n() {
    for row in rows()
        .iter()
        .filter(|row| row.unit == Unit::NanosecondsPerOperation)
    {
        for lines in [PROGRAM_CHECK_LINES, PROGRAM_CHECK_LINES * 2] {
            assert_eq!(interpreted_output_check(row, lines), Ok(()), "{}", row.name);
        }
    }
}

#[test]
fn the_print_row_checks_every_echoed_line_at_both_sizes() {
    let row = rows()
        .into_iter()
        .find(|row| row.name == "native/print")
        .expect("native/print");
    let Input::Lines { text, .. } = &row.input else {
        panic!("native/print reads lines");
    };
    let check = row.check.expect("a check");
    for lines in [PROGRAM_CHECK_LINES, PROGRAM_CHECK_LINES * 2] {
        let sum = lines * (lines + 1) / 2;
        assert_eq!(
            check_output(&check, text, lines, &format!("{sum}\n")),
            Err(format!(
                "for {lines} lines it printed 0 echoed lines, not {lines}"
            ))
        );
        assert_eq!(interpreted_output_check(&row, lines), Ok(()));
    }
}

fn failure(record: &Record) -> Option<&str> {
    match record.attempts.last().map(|attempt| &attempt.verdict) {
        Some(Verdict::Failed(reason)) => Some(reason),
        _ => None,
    }
}

const ADD_ROUND: &str = "while step < 10 {";
const ADDITION: &str = "sum = sum + number;";

fn bench_text(name: &str) -> String {
    fs::read_to_string(repo_root().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn the_add_program_adds_a_hundred_times_a_round_for_ten_rounds() {
    let add = bench_text("bench/programs/add.papx");
    let lines: Vec<&str> = add.lines().map(str::trim).collect();
    assert_eq!(lines.iter().filter(|line| **line == ADD_ROUND).count(), 1);
    assert_eq!(lines.iter().filter(|line| **line == ADDITION).count(), 100);
    let round = lines
        .iter()
        .position(|line| *line == ADD_ROUND)
        .expect("a round");
    assert!(
        lines[round + 1..=round + 100]
            .iter()
            .all(|line| *line == ADDITION),
        "{add}"
    );
}

#[test]
fn the_wrong_sum_probe_is_the_add_program_with_one_round_more() {
    let add = bench_text("bench/programs/add.papx");
    assert_eq!(
        bench_text("bench/probes/wrong-sum.papx"),
        add.replace(ADD_ROUND, "while step <= 10 {")
    );
}

#[test]
fn the_native_runner_fails_a_wrong_sum_before_timing_it() {
    let timer = FlatTimer::new("wrong-sum");
    let record = timer.settle(&probe("wrong-sum"));
    assert_eq!(
        failure(&record),
        Some("for 200000 lines it printed 22000110000000, not 20000100000000")
    );
    assert_eq!(record.attempts.len(), 1);
    assert_eq!(timer.timed(), 0);
}

#[test]
fn the_native_runner_fails_a_program_that_ignores_its_input_before_timing_it() {
    let timer = FlatTimer::new("fixed-value");
    let record = timer.settle(&probe("fixed-value"));
    assert_eq!(
        failure(&record),
        Some("for 2000 lines it printed 500500000, not 2001000000")
    );
    assert_eq!(timer.timed(), 0);
}

#[test]
fn the_bounded_work_probe_passes_its_output_checks_and_flat_timings_are_work_not_observed() {
    let row = probe("bounded-work");
    let Input::Lines { count, .. } = row.input else {
        panic!("the probe reads lines");
    };
    for lines in [count, count * 2] {
        assert_eq!(interpreted_output_check(&row, lines), Ok(()));
    }
    let timer = FlatTimer::new("bounded-work");
    let record = timer.settle(&row);
    assert!(record.value().is_none(), "{record:?}");
    assert!(
        record
            .attempts
            .iter()
            .all(|a| a.verdict == Verdict::Rejected(Rejection::WorkNotObserved(1.0))),
        "{record:?}"
    );
    assert_eq!(timer.timed(), 2 * BATCHES * record.attempts.len());
}

#[test]
fn the_host_writes_a_generated_locals_program_and_times_its_row_once_with_its_fixed_timing() {
    let row = rows_by_name()["check/locals-100000"].clone();
    let timer = FlatTimer::new("locals-100000");
    let record = timer.settle(&row);
    assert_eq!(record.attempts.len(), 1, "{record:?}");
    assert_eq!(record.value(), Some(10.0), "{record:?}");
    assert_eq!(timer.timed(), 1);
}

#[test]
fn a_child_that_exits_before_reading_its_input_is_judged_by_its_status_and_output() {
    let unread = "x".repeat(INPUT_PAST_EVERY_PIPE_BUFFER);
    let output = pappaya(&["--version"], &unread);
    assert!(output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stdout).starts_with("pappaya "),
        "{output:?}"
    );
}

#[test]
fn only_a_broken_pipe_counts_as_input_the_child_left_unread() {
    assert!(feed::ignore_broken_pipe(Ok(())).is_ok());
    assert!(feed::ignore_broken_pipe(Err(ErrorKind::BrokenPipe.into())).is_ok());
    for kind in [
        ErrorKind::WriteZero,
        ErrorKind::PermissionDenied,
        ErrorKind::Interrupted,
        ErrorKind::Other,
    ] {
        assert_eq!(
            feed::ignore_broken_pipe(Err(kind.into())).map_err(|error| error.kind()),
            Err(kind)
        );
    }
}

#[test]
fn the_bench_readme_explains_every_row_field() {
    let readme = fs::read_to_string(repo_root().join("bench/README.md")).expect("the README");
    for field in FIELDS {
        assert!(
            readme.contains(&format!("`{field}:`")),
            "bench/README.md does not explain `{field}:`"
        );
    }
}
