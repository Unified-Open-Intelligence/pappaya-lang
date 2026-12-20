use pappaya_bench::judge::{
    BATCHES, Depth, LOAD_LIMIT, MAX_WARMUP_RUNS, MIN_WARMUP_RUNS, NOISE_LIMIT, Observation,
    RUNS_PER_BATCH, Rejection, Sized, TIMED_RUNS, Timing, Verdict, WARMUP_TIME, check_batch,
    check_runs, judge, judge_load, warmup_runs,
};
use pappaya_bench::results::render_record;
use pappaya_bench::row::{Row, parse_row};
use pappaya_bench::runner::{Attempt, Record};
use std::time::Duration;

fn timing(median: f64, min: f64, max: f64) -> Timing {
    Timing {
        median,
        min,
        max,
        deviation: 0.0,
        runs: 10,
        batches: 5,
        warmups: 3,
    }
}

fn steady(median: f64) -> Timing {
    timing(median, median * 0.98, median * 1.02)
}

fn command_row() -> Row {
    parse_row(
        "native/hello",
        "program: bench/programs/hello.papx\ninput: none\ncommand: {binary}\nunit: ms\n",
    )
    .expect("valid")
}

fn operation_row() -> Row {
    parse_row(
        "native/add",
        "program: bench/programs/add.papx
input: 100000 lines, each its line number
command: {binary}
unit: ns per operation
operations per line: 1000
check: the sum of the line numbers, 1000 times
",
    )
    .expect("valid")
}

fn size_row() -> Row {
    parse_row(
        "size/hello",
        "program: bench/programs/hello.papx\ninput: none\ncommand: pappaya build {program} -o {binary}\nunit: bytes\n",
    )
    .expect("valid")
}

fn growth_row() -> Row {
    parse_row(
        "check/english-nesting",
        "program: nested negatives, 200 and 800 deep\ninput: none\ncommand: pappaya check {program}\nunit: times\nstatus: 3\n",
    )
    .expect("valid")
}

#[test]
fn a_timed_row_is_not_measured_above_the_load_limit() {
    assert_eq!(LOAD_LIMIT, 2.0);
    assert_eq!(judge_load(&command_row(), 2.0), None);
    assert_eq!(
        judge_load(&command_row(), 2.01),
        Some(Rejection::Load(2.01))
    );
    assert_eq!(judge_load(&size_row(), 9.0), None);
}

#[test]
fn a_steady_command_passes_with_its_median_in_milliseconds() {
    assert_eq!(
        judge(&command_row(), &Observation::Command(steady(0.002))),
        Verdict::Passed(2.0)
    );
}

#[test]
fn a_spread_over_ten_percent_of_the_median_is_noisy() {
    let at_limit = timing(10.0, 9.5, 10.5);
    assert!(matches!(
        judge(&command_row(), &Observation::Command(at_limit)),
        Verdict::Passed(_)
    ));
    let over = timing(10.0, 9.5, 10.51);
    match judge(&command_row(), &Observation::Command(over)) {
        Verdict::Rejected(Rejection::Noisy(spread)) => assert!((spread - 0.101).abs() < 1e-9),
        other => panic!("{other:?}"),
    }
}

#[test]
fn nanoseconds_per_operation_cancel_start_up() {
    let observation = Observation::Operation {
        lines: 100_000,
        single: steady(0.0215),
        double: steady(0.0415),
    };
    match judge(&operation_row(), &observation) {
        Verdict::Passed(ns) => assert!((ns - 0.2).abs() < 1e-9, "{ns}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn work_that_does_not_grow_with_the_input_is_not_observed() {
    let observation = Observation::Operation {
        lines: 100_000,
        single: steady(0.0020),
        double: steady(0.0029),
    };
    match judge(&operation_row(), &observation) {
        Verdict::Rejected(Rejection::WorkNotObserved(ratio)) => {
            assert!((ratio - 1.45).abs() < 1e-9, "{ratio}")
        }
        other => panic!("{other:?}"),
    }
    let just_enough = Observation::Operation {
        lines: 100_000,
        single: steady(0.5),
        double: steady(0.75),
    };
    assert!(matches!(
        judge(&operation_row(), &just_enough),
        Verdict::Passed(_)
    ));
}

#[test]
fn work_that_does_not_grow_is_not_observed_even_when_the_timings_are_noisy() {
    let observation = Observation::Operation {
        lines: 1_000,
        single: timing(0.0020, 0.0016, 0.0026),
        double: timing(0.0021, 0.0017, 0.0027),
    };
    assert!(matches!(
        judge(&operation_row(), &observation),
        Verdict::Rejected(Rejection::WorkNotObserved(_))
    ));
}

#[test]
fn either_timing_of_an_operation_row_can_make_it_noisy() {
    let observation = Observation::Operation {
        lines: 100_000,
        single: steady(0.02),
        double: timing(0.04, 0.035, 0.045),
    };
    assert!(matches!(
        judge(&operation_row(), &observation),
        Verdict::Rejected(Rejection::Noisy(_))
    ));
}

#[test]
fn a_growth_row_is_the_deep_median_over_the_shallow_one() {
    let observation = Observation::Growth {
        shallow: Depth {
            depth: 200,
            timing: steady(0.25),
        },
        deep: Depth {
            depth: 800,
            timing: steady(2.0),
        },
    };
    assert_eq!(judge(&growth_row(), &observation), Verdict::Passed(8.0));
}

fn scaling_row() -> Row {
    parse_row(
        "run/index-sum",
        "program: bench/programs/index-sum.papx\ninput: none\nsizes: 4000 8000 16000 32000\ncommand: pappaya run {program} {size}\nunit: times\nbar: under 2.5\n",
    )
    .expect("valid")
}

fn scaled(medians: [f64; 4]) -> Observation {
    Observation::Scaling(
        [4000, 8000, 16000, 32000]
            .into_iter()
            .zip(medians)
            .map(|(size, median)| Sized {
                size,
                timing: steady(median),
            })
            .collect(),
    )
}

fn bar_line(medians: [f64; 4]) -> String {
    let row = scaling_row();
    let observation = scaled(medians);
    let record = Record {
        attempts: vec![Attempt {
            load: 0.5,
            verdict: judge(&row, &observation),
            observation: Some(observation),
        }],
        row,
    };
    let text = render_record(&record);
    text.lines()
        .find(|line| line.starts_with("bar: "))
        .expect("a bar line")
        .to_string()
}

#[test]
fn a_scaling_row_is_its_largest_step_from_one_size_to_the_next() {
    assert_eq!(
        judge(&scaling_row(), &scaled([0.25, 0.5, 1.125, 2.25])),
        Verdict::Passed(2.25)
    );
    assert_eq!(
        bar_line([0.25, 0.5, 1.125, 2.25]),
        "bar: under 2.5 times, met"
    );
    assert_eq!(
        bar_line([0.25, 0.5, 1.0, 2.625]),
        "bar: under 2.5 times, missed"
    );
    assert_eq!(
        bar_line([0.25, 0.75, 1.5, 3.0]),
        "bar: under 2.5 times, missed"
    );
}

#[test]
fn a_scaling_row_with_any_noisy_size_is_noisy() {
    let mut observation = scaled([0.25, 0.5, 1.0, 2.0]);
    if let Observation::Scaling(sizes) = &mut observation {
        sizes[2].timing = timing(1.0, 0.9, 1.15);
    }
    assert!(matches!(
        judge(&scaling_row(), &observation),
        Verdict::Rejected(Rejection::Noisy(_))
    ));
}

#[test]
fn a_fixed_timing_batch_must_give_exactly_its_runs() {
    assert_eq!(check_runs(&[0.1; 10], 10), Ok(()));
    assert_eq!(
        check_runs(&[0.1; 9], 10),
        Err("a batch's report gives 9 timed runs, not 10".to_string())
    );
}

#[test]
fn a_value_that_is_not_a_finite_number_fails_its_row() {
    let observation = Observation::Growth {
        shallow: Depth {
            depth: 200,
            timing: timing(0.0, 0.0, 0.0),
        },
        deep: Depth {
            depth: 800,
            timing: steady(2.0),
        },
    };
    assert_eq!(
        judge(&growth_row(), &observation),
        Verdict::Failed("its value, inf times, is not a finite number above zero".to_string())
    );
}

#[test]
fn a_size_row_is_its_byte_count() {
    assert_eq!(
        judge(&size_row(), &Observation::Size(395_216)),
        Verdict::Passed(395_216.0)
    );
}

#[test]
fn rejections_are_retried_and_failures_and_passes_are_not() {
    assert!(Verdict::Rejected(Rejection::Load(3.0)).retried());
    assert!(Verdict::Rejected(Rejection::Noisy(0.2)).retried());
    assert!(Verdict::Rejected(Rejection::WorkNotObserved(1.1)).retried());
    assert!(!Verdict::Failed("printed 1, expected 2".to_string()).retried());
    assert!(!Verdict::Passed(1.0).retried());
}

#[test]
fn every_rejection_says_its_reason_in_words() {
    assert_eq!(Rejection::Load(2.53).to_string(), "not measured: load 2.53");
    assert_eq!(Rejection::Noisy(0.142).to_string(), "noisy: spread 14.2%");
    assert_eq!(
        Rejection::WorkNotObserved(1.07).to_string(),
        "work not observed: t(2N) is 1.07 times t(N)"
    );
}

#[test]
fn warm_ups_fill_a_second_at_the_pace_of_one_untimed_run() {
    assert_eq!(WARMUP_TIME, Duration::from_secs(1));
    assert_eq!(warmup_runs(Duration::from_micros(1_300)), 770);
    assert_eq!(warmup_runs(Duration::from_millis(11)), 91);
    assert_eq!(warmup_runs(Duration::from_millis(35)), 29);
    assert_eq!(warmup_runs(Duration::from_millis(250)), 4);
}

#[test]
fn a_run_of_a_third_of_a_second_or_more_still_gets_three_warm_ups() {
    assert_eq!(MIN_WARMUP_RUNS, 3);
    assert_eq!(warmup_runs(Duration::from_millis(334)), MIN_WARMUP_RUNS);
    assert_eq!(warmup_runs(Duration::from_secs(3)), MIN_WARMUP_RUNS);
}

#[test]
fn a_run_too_quick_to_time_gets_at_most_two_thousand_warm_ups() {
    assert_eq!(MAX_WARMUP_RUNS, 2_000);
    assert_eq!(warmup_runs(Duration::from_micros(500)), MAX_WARMUP_RUNS);
    assert_eq!(warmup_runs(Duration::from_micros(100)), MAX_WARMUP_RUNS);
    assert_eq!(warmup_runs(Duration::ZERO), MAX_WARMUP_RUNS);
}

#[test]
fn the_ten_timed_runs_are_taken_two_at_a_time_in_five_batches() {
    assert_eq!(TIMED_RUNS, 10);
    assert_eq!(BATCHES, 5);
    assert_eq!(RUNS_PER_BATCH, 2);
}

#[test]
fn a_batch_must_give_two_times_each_a_number_of_seconds_above_zero() {
    assert_eq!(check_batch(&[0.0011, 0.0012]), Ok(()));
    for times in [vec![0.0011], vec![0.0011; 3], Vec::new()] {
        assert_eq!(
            check_batch(&times),
            Err(format!(
                "a batch's report gives {} timed runs, not {RUNS_PER_BATCH}",
                times.len()
            ))
        );
    }
    for bad in [0.0, -0.001, f64::NAN, f64::INFINITY] {
        assert_eq!(
            check_batch(&[0.0011, bad]),
            Err("hyperfine gave a time that is not a number of seconds above zero".to_string())
        );
    }
}

fn batches_of(times: &[[f64; RUNS_PER_BATCH]; BATCHES]) -> Vec<Vec<f64>> {
    times.iter().map(|batch| batch.to_vec()).collect()
}

#[test]
fn a_timing_is_the_median_min_max_and_deviation_of_every_run_of_its_batches() {
    let batches = batches_of(&[
        [0.0013, 0.0011],
        [0.0012, 0.0016],
        [0.0010, 0.0014],
        [0.0018, 0.0015],
        [0.0019, 0.0017],
    ]);
    let timing = Timing::of_batches(&batches, 770).expect("a timing");
    assert!((timing.median - 0.00145).abs() < 1e-12, "{timing:?}");
    assert_eq!((timing.min, timing.max), (0.0010, 0.0019));
    assert!(
        (timing.deviation - 0.000302765035).abs() < 1e-12,
        "{timing:?}"
    );
    assert_eq!((timing.runs, timing.batches, timing.warmups), (10, 5, 770));
}

#[test]
fn a_timing_with_no_runs_or_a_time_that_is_not_a_number_is_refused() {
    assert_eq!(
        Timing::of_batches(&[], 770),
        Err("hyperfine timed no runs".to_string())
    );
    assert_eq!(
        Timing::of_batches(&[vec![0.001, f64::NAN]], 770),
        Err("hyperfine gave a time that is not a number of seconds".to_string())
    );
}

#[test]
fn one_batch_slower_than_the_rest_by_more_than_ten_percent_makes_the_row_noisy() {
    let mut times = [[0.010, 0.0101]; BATCHES];
    times[2] = [0.0115, 0.0116];
    let timing = Timing::of_batches(&batches_of(&times), 91).expect("a timing");
    assert!(timing.spread() > NOISE_LIMIT, "{timing:?}");
    assert!(matches!(
        judge(&command_row(), &Observation::Command(timing)),
        Verdict::Rejected(Rejection::Noisy(_))
    ));
}

#[test]
fn one_slow_batch_does_not_move_the_median() {
    let mut times = [[0.0100, 0.0101]; BATCHES];
    times[0] = [0.0108, 0.0109];
    let timing = Timing::of_batches(&batches_of(&times), 91).expect("a timing");
    assert!((timing.median - 0.0101).abs() < 1e-12, "{timing:?}");
    assert_eq!(
        judge(&command_row(), &Observation::Command(timing)),
        Verdict::Passed(timing.median * 1e3)
    );
}
