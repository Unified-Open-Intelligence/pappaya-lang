use pappaya_bench::judge::{Observation, Rejection, Timing, Verdict};
use pappaya_bench::results::{
    Header, Value, compare, render, render_comparison, render_record, values,
};
use pappaya_bench::row::{Unit, parse_row};
use pappaya_bench::runner::{Attempt, Record};
use std::path::PathBuf;
use std::process::Command;

fn timing(median: f64, min: f64, max: f64) -> Timing {
    Timing {
        median,
        min,
        max,
        deviation: 0.00005,
        runs: 10,
        batches: 5,
        warmups: 770,
    }
}

fn header() -> Header {
    Header {
        commit: "0123456789abcdef0123456789abcdef01234567 (clean tree)".to_string(),
        machine: "Apple M4 Pro (Mac16,8), 14 cores".to_string(),
        target: "aarch64-apple-darwin".to_string(),
        system: "macOS 27.2.1 (26B131)".to_string(),
        rustc: "rustc 1.100.1 (20ddd0171 2026-11-25)".to_string(),
        hyperfine: "hyperfine 2.0.0".to_string(),
        started: "2026-12-13 21:30:05 UTC".to_string(),
        load_at_start: [1.2, 1.5, 1.7],
        load_at_end: [1.3, 1.4, 1.6],
    }
}

fn hello_record() -> Record {
    let row = parse_row(
        "native/hello",
        "program: bench/programs/hello.papx\ninput: none\ncommand: {binary}\nunit: ms\n",
    )
    .expect("valid");
    Record {
        row,
        attempts: vec![
            Attempt {
                load: 2.53,
                observation: None,
                verdict: Verdict::Rejected(Rejection::Load(2.53)),
            },
            Attempt {
                load: 1.4,
                observation: Some(Observation::Command(timing(0.002, 0.0016, 0.0025))),
                verdict: Verdict::Rejected(Rejection::Noisy(0.45)),
            },
            Attempt {
                load: 1.1,
                observation: Some(Observation::Command(timing(0.0019, 0.00185, 0.00195))),
                verdict: Verdict::Passed(1.9),
            },
        ],
    }
}

fn add_record() -> Record {
    let row = parse_row(
        "native/add",
        "program: bench/programs/add.papx
input: 100000 lines, each its line number
command: {binary}
unit: ns per operation
operations per line: 1000
check: the sum of the line numbers, 1000 times
",
    )
    .expect("valid");
    Record {
        row,
        attempts: vec![Attempt {
            load: 0.9,
            observation: Some(Observation::Operation {
                lines: 100_000,
                single: timing(0.0215, 0.021, 0.022),
                double: timing(0.0415, 0.041, 0.042),
            }),
            verdict: Verdict::Passed(0.2),
        }],
    }
}

fn failed_record() -> Record {
    let row = parse_row(
        "probes/wrong-sum",
        "program: bench/probes/wrong-sum.papx
input: 1000 lines, each its line number
command: {binary}
unit: ns per operation
operations per line: 1000
check: the sum of the line numbers, 1000 times
",
    )
    .expect("valid");
    Record {
        row,
        attempts: vec![Attempt {
            load: 0.9,
            observation: None,
            verdict: Verdict::Failed(
                "for 1000 lines it printed 500500001, not 500500000".to_string(),
            ),
        }],
    }
}

#[test]
fn a_results_file_names_the_commit_machine_target_system_rustc_and_loads() {
    let text = render(&header(), &[hello_record()]);
    for line in [
        "commit: 0123456789abcdef0123456789abcdef01234567 (clean tree)",
        "machine: Apple M4 Pro (Mac16,8), 14 cores",
        "target: aarch64-apple-darwin",
        "system: macOS 27.2.1 (26B131)",
        "rustc: rustc 1.100.1 (20ddd0171 2026-11-25)",
        "hyperfine: hyperfine 2.0.0",
        "started: 2026-12-13 21:30:05 UTC",
        "load averages at start: 1.20 1.50 1.70",
        "load averages at end: 1.30 1.40 1.60",
        "rules: hyperfine -N; 10 timed runs, taken 2 at a time in 5 batches, each batch after as many warm-ups as fill 1 s at the pace of the faster of 2 untimed runs (at least 3, at most 2000); the two sizes of a row in ns per operation, or in times with no sizes line, are timed in turn; a timed row is not measured above load 2.00, is noisy when (max - min) / median of its 10 timed runs is above 10%, shows no work when t(2N) is under 1.5 times t(N); a row with sizes times them in turn and its value is the largest median of a size over the median of the size before; a row with a timing line is timed once, with exactly its warm-ups and runs and no untimed runs; and a timed row is rerun after a 60 s pause at most 3 more times",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "{line} missing in:\n{text}"
        );
    }
}

#[test]
fn every_attempt_stays_in_the_file_with_its_reason() {
    let text = render(&header(), &[hello_record()]);
    let expected = "row native/hello
attempt 1: load 2.53; not measured: load 2.53
attempt 2: load 1.40; median 2.000 ms, min 1.600 ms, max 2.500 ms, standard deviation 0.050 ms, 10 runs in 5 batches, each after 770 warm-ups; noisy: spread 45.0%
attempt 3: load 1.10; median 1.900 ms, min 1.850 ms, max 1.950 ms, standard deviation 0.050 ms, 10 runs in 5 batches, each after 770 warm-ups; passed
value: 1.9 ms
";
    assert!(text.contains(expected), "{text}");
}

#[test]
fn an_operation_attempt_shows_both_sizes() {
    let text = render(&header(), &[add_record()]);
    assert!(
        text.contains(
            "attempt 1: load 0.90; 100000 lines: median 21.50 ms, min 21.00 ms, max 22.00 ms, standard deviation 0.050 ms, 10 runs in 5 batches, each after 770 warm-ups; 200000 lines: median 41.50 ms, min 41.00 ms, max 42.00 ms, standard deviation 0.050 ms, 10 runs in 5 batches, each after 770 warm-ups; passed\nvalue: 0.2 ns per operation\n"
        ),
        "{text}"
    );
}

#[test]
fn a_rejected_or_failed_row_has_no_value_anyone_may_cite() {
    let mut never = hello_record();
    never.attempts.pop();
    let text = render(&header(), &[never, failed_record()]);
    assert!(
        text.contains("value: rejected, not to be cited (noisy: spread 45.0%)\n"),
        "{text}"
    );
    assert!(
        text.contains(
            "attempt 1: load 0.90; failed: for 1000 lines it printed 500500001, not 500500000\nvalue: failed, not to be cited\n"
        ),
        "{text}"
    );
}

#[test]
fn a_bar_is_reported_as_met_missed_or_not_judged() {
    let mut record = hello_record();
    record.row.bar = Some(5.0);
    assert!(
        render_record(&record).ends_with("value: 1.9 ms\nbar: under 5 ms, met\n"),
        "{}",
        render_record(&record)
    );
    record.row.bar = Some(1.9);
    assert!(
        render_record(&record).ends_with("bar: under 1.9 ms, missed\n"),
        "{}",
        render_record(&record)
    );
    record.row.bar = Some(1.0);
    assert!(
        render_record(&record).ends_with("value: 1.9 ms\nbar: under 1 ms, missed\n"),
        "{}",
        render_record(&record)
    );
    record.row.bar = Some(1.9);
    record.attempts.pop();
    assert!(
        render_record(&record).ends_with("bar: under 1.9 ms, not judged: the row has no value\n"),
        "{}",
        render_record(&record)
    );
    assert!(!render_record(&hello_record()).contains("bar: "));
}

#[test]
fn values_are_read_back_from_a_results_file() {
    let mut never = hello_record();
    never.attempts.pop();
    never.row.name = "native/never".to_string();
    let text = render(&header(), &[hello_record(), add_record(), never]);
    let read = values(&text).expect("a results file");
    assert_eq!(
        read.get("native/hello"),
        Some(&Value::Measured {
            amount: 1.9,
            unit: Unit::Milliseconds
        })
    );
    assert_eq!(
        read.get("native/add"),
        Some(&Value::Measured {
            amount: 0.2,
            unit: Unit::NanosecondsPerOperation
        })
    );
    assert!(matches!(read.get("native/never"), Some(Value::Rejected(_))));
}

fn measured(amount: f64) -> Value {
    Value::Measured {
        amount,
        unit: Unit::Milliseconds,
    }
}

#[test]
fn only_a_row_more_than_five_percent_slower_is_flagged() {
    let old = [
        ("a/slower", measured(100.0)),
        ("a/exactly-five", measured(100.0)),
        ("a/faster", measured(100.0)),
        ("a/rejected", measured(100.0)),
        ("a/gone", measured(100.0)),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_string(), value))
    .collect();
    let new = [
        ("a/slower", measured(105.1)),
        ("a/exactly-five", measured(105.0)),
        ("a/faster", measured(90.0)),
        (
            "a/rejected",
            Value::Rejected("noisy: spread 12.0%".to_string()),
        ),
        ("a/new", measured(1.0)),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_string(), value))
    .collect();
    let comparisons = compare(&old, &new);
    let flagged: Vec<&str> = comparisons
        .iter()
        .filter(|c| c.flagged)
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(flagged, ["a/slower"]);
    let text = render_comparison(&comparisons);
    for line in [
        "a/exactly-five: 105 ms against 100 ms, 5.00% slower",
        "a/faster: 90 ms against 100 ms, 10.00% faster",
        "a/gone: not compared (not in the new results)",
        "a/new: not compared (not in the old results)",
        "a/rejected: not compared (rejected in the new results)",
        "a/slower: 105.1 ms against 100 ms, 5.10% slower, flagged: more than 5% slower",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "{line} missing in:\n{text}"
        );
    }
}

fn hello_valued(name: &str, value: f64) -> Record {
    let mut record = hello_record();
    record.row.name = name.to_string();
    record.attempts[2].verdict = Verdict::Passed(value);
    record
}

#[test]
fn exactly_five_percent_is_not_flagged_and_just_over_is_after_a_round_trip_through_files() {
    let before = render(
        &header(),
        &[
            hello_valued("a/exactly-five", 100.0),
            hello_valued("a/just-over", 100.0),
            hello_valued("a/hundredth-over", 666.4),
        ],
    );
    let after = render(
        &header(),
        &[
            hello_valued("a/exactly-five", 105.0),
            hello_valued("a/just-over", 105.01),
            hello_valued("a/hundredth-over", 699.7200001),
        ],
    );
    let comparisons = compare(
        &values(&before).expect("the old file"),
        &values(&after).expect("the new file"),
    );
    let flagged: Vec<&str> = comparisons
        .iter()
        .filter(|c| c.flagged)
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(flagged, ["a/hundredth-over", "a/just-over"]);
}

#[test]
fn a_value_is_stored_at_full_precision() {
    let text = render(&header(), &[hello_valued("a/precise", 666.4321000000001)]);
    assert!(text.contains("\nvalue: 666.4321000000001 ms\n"), "{text}");
    assert_eq!(
        values(&text).expect("a results file").get("a/precise"),
        Some(&measured(666.4321000000001))
    );
}

#[test]
fn a_results_file_naming_a_row_twice_is_refused() {
    let text = render(
        &header(),
        &[hello_valued("a/twice", 1.0), hello_valued("a/twice", 2.0)],
    );
    assert_eq!(
        values(&text),
        Err("row a/twice appears more than once".to_string())
    );
}

#[test]
fn a_value_that_is_not_a_finite_positive_number_is_refused() {
    let good = render(&header(), &[hello_valued("a/one", 1.0)]);
    for bad in ["inf", "NaN", "-1", "0"] {
        let text = good.replace("value: 1 ms", &format!("value: {bad} ms"));
        assert_eq!(
            values(&text),
            Err(format!("`{bad}` is not a finite number above zero")),
            "{text}"
        );
    }
}

fn scratch_file(name: &str, text: &str) -> PathBuf {
    let file = std::env::temp_dir().join(format!(
        "pappaya-bench-results-{}-{name}",
        std::process::id()
    ));
    std::fs::write(&file, text).expect("a scratch file");
    file
}

#[test]
fn compare_flags_a_slower_row_and_still_exits_zero() {
    let mut slower = hello_record();
    slower.attempts[2].verdict = Verdict::Passed(2.1);
    let old = scratch_file("old.txt", &render(&header(), &[hello_record()]));
    let new = scratch_file("new.txt", &render(&header(), &[slower]));
    let output = Command::new(env!("CARGO_BIN_EXE_pappaya-bench"))
        .arg("compare")
        .arg(&old)
        .arg(&new)
        .output()
        .expect("pappaya-bench runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(
        stdout.contains(
            "native/hello: 2.1 ms against 1.9 ms, 10.53% slower, flagged: more than 5% slower"
        ),
        "{stdout}"
    );
    std::fs::remove_file(old).expect("clean up");
    std::fs::remove_file(new).expect("clean up");
}
