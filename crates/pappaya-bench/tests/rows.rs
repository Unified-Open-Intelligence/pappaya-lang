use pappaya_bench::expected::{Check, CheckError};
use pappaya_bench::row::{
    CACHE_VARIABLE, Cache, FIELDS, FixedTiming, Input, LineText, MAX_GENERATED_LINES,
    MAX_GENERATED_LOCALS, MAX_INPUT_LINES, MAX_NESTING_DEPTH, Program, RowError, Unit, parse_row,
    rows_in,
};
use std::fs;
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("pappaya-bench-rows-{}-{name}", std::process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir).expect("an old scratch folder is removed");
    }
    fs::create_dir_all(&dir).expect("a scratch folder");
    dir
}

const COLD_BUILD: &str = "program: bench/programs/hello.papx
input: none
command: pappaya build {program} -o {work}/hello
unit: ms
cache: cold
";

const OPERATION: &str = "program: bench/programs/add.papx
input: 200000 lines, each its line number
command: {binary}
unit: ns per operation
operations per line: 1000
check: the sum of the line numbers, 1000 times
";

#[test]
fn a_command_row_names_its_program_input_command_and_unit() {
    let row = parse_row("build/hello-cold", COLD_BUILD).expect("a valid row");
    assert_eq!(row.name, "build/hello-cold");
    assert_eq!(
        row.program,
        Program::File("bench/programs/hello.papx".to_string())
    );
    assert_eq!(row.input, Input::None);
    assert_eq!(
        row.command,
        ["pappaya", "build", "{program}", "-o", "{work}/hello"]
    );
    assert_eq!(row.unit, Unit::Milliseconds);
    assert_eq!(row.cache, Cache::Cold);
    assert_eq!(row.status, 0);
}

#[test]
fn an_operation_row_names_its_lines_operations_and_check() {
    let row = parse_row("native/add", OPERATION).expect("a valid row");
    assert_eq!(
        row.input,
        Input::Lines {
            count: 200_000,
            text: LineText::Number
        }
    );
    assert_eq!(row.unit, Unit::NanosecondsPerOperation);
    assert_eq!(row.operations_per_line, Some(1000));
    assert_eq!(row.check, Some(Check::SumOfLineNumbers { times: 1000 }));
    assert_eq!(row.cache, Cache::Shared);
}

#[test]
fn lines_may_all_hold_one_text() {
    let text = OPERATION.replace("each its line number", "each \"20\"");
    let text = text.replace(
        "the sum of the line numbers, 1000 times",
        "fib(20) times the line count",
    );
    let row = parse_row("native/call", &text).expect("a valid row");
    assert_eq!(
        row.input,
        Input::Lines {
            count: 200_000,
            text: LineText::Fixed("20".to_string())
        }
    );
    assert_eq!(row.check, Some(Check::FibTimesLineCount { n: 20 }));
}

#[test]
fn generated_and_nested_programs_are_named_by_their_size() {
    let generated = COLD_BUILD.replace("bench/programs/hello.papx", "generated, 100000 lines");
    assert_eq!(
        parse_row("check/big", &generated).expect("valid").program,
        Program::Generated { lines: 100_000 }
    );
    let locals = COLD_BUILD.replace("bench/programs/hello.papx", "generated, 100000 locals");
    assert_eq!(
        parse_row("check/locals", &locals).expect("valid").program,
        Program::Locals { count: 100_000 }
    );
    let nested = "program: nested negatives, 200 and 800 deep
input: none
command: pappaya check {program}
unit: times
status: 3
";
    let row = parse_row("check/nesting", nested).expect("valid");
    assert_eq!(
        row.program,
        Program::Nested {
            shallow: 200,
            deep: 800
        }
    );
    assert_eq!(row.status, 3);
}

#[test]
fn an_environment_line_sets_one_variable() {
    let text = format!("{COLD_BUILD}environment: RUSTC=/usr/bin/false\nstatus: 69\n");
    let row = parse_row("build/emit", &text).expect("valid");
    assert_eq!(
        row.environment,
        [("RUSTC".to_string(), "/usr/bin/false".to_string())]
    );
    assert_eq!(row.status, 69);
}

#[test]
fn a_bar_is_a_number_above_zero_in_the_rows_unit() {
    let row = parse_row("build/hello-cold", COLD_BUILD).expect("valid");
    assert_eq!(row.bar, None);
    let text = format!("{COLD_BUILD}bar: under 5000\n");
    let row = parse_row("build/hello-cold", &text).expect("valid");
    assert_eq!(row.bar, Some(5000.0));
}

#[test]
fn an_input_file_is_named_in_the_command() {
    let text = "program: examples/csv-total.papx
input: examples/data/sales.csv
command: {binary} {input} cents
unit: ms
";
    let row = parse_row("native/csv-total-sales", text).expect("valid");
    assert_eq!(
        row.input,
        Input::File("examples/data/sales.csv".to_string())
    );
    let unnamed = text.replace("{input} ", "");
    assert_eq!(
        parse_row("x", &unnamed),
        Err(RowError::InputFileWithoutPlaceholder)
    );
}

#[test]
fn an_input_file_may_name_its_sha256_and_only_an_input_file_may() {
    let digest = "949746fdc88d78eb053a8ceaa1cd0bed7fd9f809264e36b895e1469635453118";
    let text = format!(
        "program: examples/csv-total.papx\ninput: bench/inputs/sales-2.5mb.csv\ninput sha256: {digest}\ncommand: pappaya run {{program}} {{input}} cents\nunit: ms\n"
    );
    let row = parse_row("run/csv-total", &text).expect("valid");
    assert_eq!(row.input_sha256.as_deref(), Some(digest));
    assert_eq!(
        parse_row("build/hello-cold", COLD_BUILD)
            .expect("valid")
            .input_sha256,
        None
    );
    for wrong in [
        &digest[1..],
        &digest.to_uppercase(),
        &format!("{}g", &digest[1..]),
    ] {
        assert_eq!(
            parse_row("x", &text.replace(digest, wrong)),
            Err(RowError::BadDigest(wrong.to_string()))
        );
    }
    assert_eq!(
        parse_row("x", &format!("{COLD_BUILD}input sha256: {digest}\n")),
        Err(RowError::DigestWithoutInputFile)
    );
}

const SCALING: &str = "program: bench/programs/index-sum.papx
input: none
sizes: 4000 8000 16000 32000
command: pappaya run {program} {size}
unit: times
bar: under 2.5
";

#[test]
fn a_row_in_times_may_name_its_sizes_and_put_each_in_its_command() {
    let row = parse_row("run/index-sum", SCALING).expect("valid");
    assert_eq!(row.sizes, [4000, 8000, 16000, 32000]);
    assert_eq!(row.bar, Some(2.5));
    assert!(
        parse_row("build/hello-cold", COLD_BUILD)
            .expect("valid")
            .sizes
            .is_empty()
    );
}

#[test]
fn a_row_in_ms_may_fix_its_warm_ups_and_runs() {
    let text = format!("{COLD_BUILD}timing: 3 warm-ups, 10 runs\n");
    let row = parse_row("build/hello-cold", &text).expect("valid");
    assert_eq!(
        row.timing,
        Some(FixedTiming {
            warmups: 3,
            runs: 10
        })
    );
    assert_eq!(
        parse_row("build/hello-cold", COLD_BUILD)
            .expect("valid")
            .timing,
        None
    );
}

#[test]
fn a_row_with_a_mistake_is_refused_with_the_reason() {
    let cases = [
        (
            COLD_BUILD.replace("unit: ms\n", ""),
            RowError::MissingField("unit"),
        ),
        (
            format!("{COLD_BUILD}speed: fast\n"),
            RowError::UnknownField("speed".to_string()),
        ),
        (
            format!("{COLD_BUILD}unit: ms\n"),
            RowError::RepeatedField("unit".to_string()),
        ),
        (
            COLD_BUILD.replace("unit: ms", "unit: hours"),
            RowError::UnknownUnit("hours".to_string()),
        ),
        (
            OPERATION.replace("check: the sum of the line numbers, 1000 times\n", ""),
            RowError::MissingCheck,
        ),
        (
            OPERATION.replace("operations per line: 1000\n", ""),
            RowError::MissingOperationsPerLine,
        ),
        (
            OPERATION.replace("input: 200000 lines, each its line number", "input: none"),
            RowError::LinesOnlyForOperations,
        ),
        (
            format!("{COLD_BUILD}check: the sum of the line numbers\n"),
            RowError::OperationFieldsOutsideOperations,
        ),
        (
            COLD_BUILD.replace("unit: ms", "unit: bytes"),
            RowError::SizeWithoutBinary,
        ),
        (
            COLD_BUILD.replace("unit: ms", "unit: times"),
            RowError::NestedOnlyForTimes,
        ),
        (
            COLD_BUILD.replace("cache: cold", "cache: lukewarm"),
            RowError::UnknownCache("lukewarm".to_string()),
        ),
        (
            OPERATION.replace("200000 lines", "0 lines"),
            RowError::NoInputLines,
        ),
        (
            "no colon here\n".to_string(),
            RowError::NotAField("no colon here".to_string()),
        ),
        (
            COLD_BUILD.replace("{work}/hello", "{output}"),
            RowError::UnknownPlaceholder("{output}".to_string()),
        ),
        (
            format!("{COLD_BUILD}status: 256\n"),
            RowError::BadStatus("256".to_string()),
        ),
        (
            format!("{COLD_BUILD}status: -1\n"),
            RowError::BadStatus("-1".to_string()),
        ),
        (
            format!("{COLD_BUILD}bar: 5000\n"),
            RowError::BadBar("5000".to_string()),
        ),
        (
            format!("{COLD_BUILD}bar: under 0\n"),
            RowError::BadBar("under 0".to_string()),
        ),
        (
            format!("{COLD_BUILD}bar: under inf\n"),
            RowError::BadBar("under inf".to_string()),
        ),
        (
            SCALING.replace("4000 8000", "8000 4000"),
            RowError::BadSizes("8000 4000 16000 32000".to_string()),
        ),
        (
            SCALING.replace("4000 8000 16000 32000", "4000"),
            RowError::BadSizes("4000".to_string()),
        ),
        (
            SCALING.replace("4000 8000", "0 8000"),
            RowError::BadSizes("0 8000 16000 32000".to_string()),
        ),
        (SCALING.replace(" {size}", ""), RowError::SizeWithoutSizes),
        (
            COLD_BUILD.replace("{work}/hello", "{work}/{size}"),
            RowError::SizeWithoutSizes,
        ),
        (
            SCALING.replace("unit: times", "unit: ms"),
            RowError::NestedOnlyForTimes,
        ),
        (
            SCALING.replace(
                "program: bench/programs/index-sum.papx",
                "program: nested negatives, 200 and 800 deep",
            ),
            RowError::NestedOnlyForTimes,
        ),
        (
            format!("{COLD_BUILD}timing: 3 warm-ups, 1 runs\n"),
            RowError::BadTiming("3 warm-ups, 1 runs".to_string()),
        ),
        (
            format!("{COLD_BUILD}timing: 3 warmups, 10 runs\n"),
            RowError::BadTiming("3 warmups, 10 runs".to_string()),
        ),
        (
            format!("{SCALING}timing: 3 warm-ups, 10 runs\n"),
            RowError::TimingOutsideCommands,
        ),
    ];
    for (text, wanted) in cases {
        assert_eq!(parse_row("x", &text), Err(wanted), "for:\n{text}");
    }
}

#[test]
fn a_refusal_says_its_reason_in_words() {
    assert_eq!(
        RowError::MissingField("unit").to_string(),
        "has no `unit:` line"
    );
    assert_eq!(
        RowError::TooFewGeneratedLines(14).to_string(),
        "`generated, 14 lines` is too short: a generated program has at least 15 lines"
    );
    assert_eq!(
        RowError::ReservedVariable(CACHE_VARIABLE.to_string()).to_string(),
        "`environment:` may not set PAPPAYA_CACHE_DIR: the tool sets it for every row"
    );
}

#[test]
fn a_generated_program_too_short_or_too_long_is_refused_before_it_is_made() {
    let short = COLD_BUILD.replace("bench/programs/hello.papx", "generated, 14 lines");
    assert_eq!(
        parse_row("check/x", &short),
        Err(RowError::TooFewGeneratedLines(14))
    );
    let long = COLD_BUILD.replace(
        "bench/programs/hello.papx",
        &format!("generated, {} lines", MAX_GENERATED_LINES + 1),
    );
    assert_eq!(
        parse_row("check/x", &long),
        Err(RowError::TooManyGeneratedLines(MAX_GENERATED_LINES + 1))
    );
    let shortest = COLD_BUILD.replace("bench/programs/hello.papx", "generated, 15 lines");
    assert!(parse_row("check/x", &shortest).is_ok());
}

#[test]
fn a_generated_locals_program_needs_one_to_a_million_locals() {
    for count in [0, MAX_GENERATED_LOCALS + 1] {
        let refused = COLD_BUILD.replace(
            "bench/programs/hello.papx",
            &format!("generated, {count} locals"),
        );
        assert_eq!(
            parse_row("check/x", &refused),
            Err(RowError::BadLocalCount(count))
        );
    }
    assert_eq!(
        RowError::BadLocalCount(0).to_string(),
        "`generated, 0 locals` needs from 1 to 1000000 locals"
    );
    for count in [1, MAX_GENERATED_LOCALS] {
        let accepted = COLD_BUILD.replace(
            "bench/programs/hello.papx",
            &format!("generated, {count} locals"),
        );
        assert_eq!(
            parse_row("check/x", &accepted).map(|row| row.program),
            Ok(Program::Locals { count })
        );
    }
}

#[test]
fn nesting_depths_must_grow_and_stay_within_the_limit() {
    let nested = |depths: &str| {
        format!(
            "program: nested negatives, {depths} deep\ninput: none\ncommand: pappaya check {{program}}\nunit: times\nstatus: 3\n"
        )
    };
    assert_eq!(
        parse_row("check/n", &nested("800 and 200")),
        Err(RowError::BadDepths {
            shallow: 800,
            deep: 200
        })
    );
    assert_eq!(
        parse_row("check/n", &nested("0 and 200")),
        Err(RowError::BadDepths {
            shallow: 0,
            deep: 200
        })
    );
    let too_deep = MAX_NESTING_DEPTH + 1;
    assert_eq!(
        parse_row("check/n", &nested(&format!("200 and {too_deep}"))),
        Err(RowError::BadDepths {
            shallow: 200,
            deep: too_deep
        })
    );
}

#[test]
fn an_operation_row_needs_at_least_one_operation_per_line() {
    let none = OPERATION.replace("operations per line: 1000", "operations per line: 0");
    assert_eq!(parse_row("native/x", &none), Err(RowError::NoOperations));
}

#[test]
fn input_lines_past_the_limit_are_refused_before_any_input_is_written() {
    let many = OPERATION.replace("200000 lines", &format!("{} lines", MAX_INPUT_LINES + 1));
    assert_eq!(
        parse_row("native/x", &many),
        Err(RowError::TooManyInputLines(MAX_INPUT_LINES + 1))
    );
    let huge = OPERATION.replace("200000 lines", "18446744073709551615 lines");
    assert_eq!(
        parse_row("native/x", &huge),
        Err(RowError::TooManyInputLines(u64::MAX))
    );
}

#[test]
fn a_check_value_past_the_range_of_an_int_is_refused_for_the_doubled_input() {
    let fib = OPERATION
        .replace("each its line number", "each \"20\"")
        .replace(
            "the sum of the line numbers, 1000 times",
            "fib(92) times the line count",
        )
        .replace("200000 lines", "1 lines");
    assert_eq!(
        parse_row("native/x", &fib),
        Err(RowError::Check(CheckError::OutOfRange { lines: 2 }))
    );
    let sum = OPERATION.replace(
        "the sum of the line numbers, 1000 times",
        "the sum of the line numbers, 9223372036854775807 times",
    );
    assert_eq!(
        parse_row("native/x", &sum),
        Err(RowError::Check(CheckError::OutOfRange { lines: 200_000 }))
    );
    let fits = OPERATION.replace("200000 lines", "4000000 lines");
    assert!(parse_row("native/x", &fits).is_ok());
}

#[test]
fn a_row_may_not_set_the_cache_variable_itself() {
    let text = format!("{COLD_BUILD}environment: {CACHE_VARIABLE}=/tmp/elsewhere\n");
    assert_eq!(
        parse_row("build/x", &text),
        Err(RowError::ReservedVariable(CACHE_VARIABLE.to_string()))
    );
}

#[test]
fn lines_may_each_hold_the_line_count() {
    let text = OPERATION.replace("each its line number", "each the line count");
    let row = parse_row("probe", &text).expect("a valid row");
    assert_eq!(
        row.input,
        Input::Lines {
            count: 200_000,
            text: LineText::LineCount
        }
    );
}

#[test]
fn rows_are_read_from_every_row_file_below_a_folder_and_named_by_path() {
    let dir = scratch("tree");
    fs::create_dir_all(dir.join("build")).expect("folder");
    fs::create_dir_all(dir.join("native")).expect("folder");
    fs::write(dir.join("build/hello-cold.row"), COLD_BUILD).expect("write");
    fs::write(dir.join("native/add.row"), OPERATION).expect("write");
    fs::write(dir.join("native/README.md"), "not a row").expect("write");
    let rows = rows_in(&dir).expect("valid rows");
    let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["build/hello-cold", "native/add"]);
    fs::write(dir.join("native/broken.row"), "unit: ms\n").expect("write");
    let refusal = rows_in(&dir).expect_err("a broken row");
    assert!(refusal.contains("native/broken"), "{refusal}");

    fs::remove_dir_all(dir).expect("clean up");
}

#[test]
fn the_field_list_is_the_one_the_parser_reads() {
    assert_eq!(
        FIELDS,
        [
            "program",
            "input",
            "input sha256",
            "sizes",
            "timing",
            "command",
            "unit",
            "cache",
            "operations per line",
            "check",
            "status",
            "environment",
            "bar",
        ]
    );
}
