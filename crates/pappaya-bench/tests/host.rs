use pappaya_bench::host::{Host, empty_folder};
use pappaya_bench::judge::{
    BATCHES, MIN_WARMUP_RUNS, Observation, RUNS_PER_BATCH, Rejection, TIMED_RUNS, UNTIMED_RUNS,
    Verdict,
};
use pappaya_bench::row::{Row, parse_row};
use pappaya_bench::runner::{Bench, Record, settle};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const FAKE_HYPERFINE: &str = r#"#!/bin/sh
warmup=0
runs=0
prepare=""
input=""
export=""
ignore=""
command=""
while [ $# -gt 0 ]; do
    case "$1" in
        --version) echo "hyperfine 0.0.0-fake"; exit 0 ;;
        -N) shift ;;
        --warmup) warmup=$2; shift 2 ;;
        --runs) runs=$2; shift 2 ;;
        --style) shift 2 ;;
        --export-json) export=$2; shift 2 ;;
        --prepare) prepare=$2; shift 2 ;;
        --input) input=$2; shift 2 ;;
        --ignore-failure=*) ignore=${1#--ignore-failure=}; shift ;;
        *) command=$1; shift ;;
    esac
done
here="$(dirname "$0")"
echo "$warmup" >> "$here/warmups.log"
echo "$runs" >> "$here/runs.log"
echo "batch ${command##*/}" >> "$here/events.log"
call=$(wc -l < "$here/warmups.log" | tr -d ' ')
reported=$runs
[ -f "$here/reported-runs" ] && reported=$(cat "$here/reported-runs")
seconds=0.01
if [ -n "$input" ]; then
    lines=$(awk 'END { print NR }' "$input")
    echo "$lines" >> "$here/inputs.log"
    seconds=$(awk 'END { printf "%.6f", NR / 1000 }' "$input")
fi
if [ -f "$here/batch-times" ]; then
    seconds=$(sed -n "${call}p" "$here/batch-times")
fi
once() {
    [ -n "$prepare" ] && sh -c "$prepare"
    if [ -n "$input" ]; then
        FAKE_TIMED=1 sh -c "$command" < "$input" > /dev/null 2>&1
    else
        FAKE_TIMED=1 sh -c "$command" < /dev/null > /dev/null 2>&1
    fi
}
accepted() {
    [ "$1" -eq 0 ] || [ "$1" = "$ignore" ]
}
i=0
while [ $i -lt $warmup ]; do
    once
    code=$?
    accepted $code || exit 1
    i=$((i + 1))
done
measurements=""
i=0
while [ $i -lt $reported ]; do
    once
    code=$?
    accepted $code || exit 1
    [ -n "$measurements" ] && measurements="$measurements,"
    measurements="$measurements{\"time_wall_clock\": {\"value\": $seconds, \"unit\": \"second\"}, \"exit_code\": $code}"
    i=$((i + 1))
done
[ -f "$here/export-once" ] && [ "$call" -gt 1 ] && exit 0
printf '{"schema_version": 2, "results": [{"command": "x", "measurements": [%s], "summary": {"time_wall_clock": {"unit": "second", "count": %s, "mean": %s, "stddev": 0.0, "median": %s, "min": %s, "max": %s}}}]}' "$measurements" "$runs" "$seconds" "$seconds" "$seconds" "$seconds" > "$export"
"#;

const FAKE_PAPPAYA: &str = r#"#!/bin/sh
here="$(dirname "$0")"
log="$here/calls.log"
counter="$here/check-calls"
quick=125000
slow=500000
took() {
    [ -n "$FAKE_TIMED" ] && return
    echo $(($(cat "$here/clock") + $1)) > "$here/clock"
}
case "$1" in
    build)
        took $quick
        if [ -d "$PAPPAYA_CACHE_DIR" ] && [ -n "$(ls -A "$PAPPAYA_CACHE_DIR")" ]; then
            echo filled >> "$log"
        else
            echo empty >> "$log"
        fi
        mkdir -p "$PAPPAYA_CACHE_DIR"
        : > "$PAPPAYA_CACHE_DIR/runtime"
        printf '#!/bin/sh\nexit 0\n' > "$4"
        chmod +x "$4"
        ;;
    quick)
        took $quick
        exit 0
        ;;
    sized)
        [ -n "$FAKE_TIMED" ] && exit 0
        took $quick
        echo "untimed $2" >> "$here/events.log"
        exit 0
        ;;
    sleepy)
        [ -n "$FAKE_TIMED" ] && exit 0
        sleep 0.4
        exit 0
        ;;
    nest)
        [ -n "$FAKE_TIMED" ] && exit 0
        took $slow
        echo "untimed ${2##*/}" >> "$here/events.log"
        exit 0
        ;;
    lines)
        if [ -d "$PAPPAYA_CACHE_DIR" ] && [ -n "$(ls -A "$PAPPAYA_CACHE_DIR")" ]; then
            echo filled >> "$log"
        else
            echo empty >> "$log"
        fi
        mkdir -p "$PAPPAYA_CACHE_DIR"
        : > "$PAPPAYA_CACHE_DIR/runtime"
        seen="$here/lines-calls"
        echo x >> "$seen"
        calls=$(wc -l < "$seen")
        if [ "$calls" -eq 3 ] || [ "$calls" -eq 4 ]; then
            took $slow
        else
            took $quick
        fi
        sum=0
        while read -r number; do
            sum=$((sum + number))
        done
        echo "$sum"
        ;;
    slow-first|slow-untimed)
        slowed="$here/slowed"
        echo x >> "$slowed"
        runs=$(wc -l < "$slowed")
        if [ "$runs" -eq 1 ] || { [ "$1" = slow-untimed ] && [ "$runs" -le 2 ]; }; then
            took $slow
        else
            took $quick
        fi
        exit 0
        ;;
    check)
        took $quick
        calls=$(cat "$counter" 2> /dev/null || echo 0)
        calls=$((calls + 1))
        echo $calls > "$counter"
        [ $calls -le 2 ] && exit 3
        exit 0
        ;;
esac
"#;

const QUICK: Duration = Duration::from_micros(125_000);
const SLOW: Duration = Duration::from_micros(500_000);
const QUICK_WARMUPS: usize = 8;

struct Fixture {
    root: PathBuf,
}

struct Steady {
    host: Host,
}

impl Bench for Steady {
    fn load(&mut self) -> f64 {
        0.5
    }

    fn measure(&mut self, row: &Row) -> Result<Observation, String> {
        self.host.measure(row)
    }

    fn pause(&mut self) {}
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let root =
            std::env::temp_dir().join(format!("pappaya-bench-host-{}-{name}", std::process::id()));
        if root.exists() {
            fs::remove_dir_all(&root).expect("an old fixture is removed");
        }
        fs::create_dir_all(root.join("repo")).expect("a fixture repo");
        fs::create_dir_all(root.join("scratch")).expect("a scratch folder");
        fs::write(root.join("repo/hello.papx"), "").expect("a program");
        fs::write(root.join("clock"), "0").expect("a fake clock at zero");
        script(&root.join("pappaya"), FAKE_PAPPAYA);
        script(&root.join("hyperfine"), FAKE_HYPERFINE);
        Fixture { root }
    }

    fn host(&self) -> Host {
        self.real_clock_host()
            .with_stopwatch(fake_stopwatch(self.root.join("clock")))
    }

    fn real_clock_host(&self) -> Host {
        Host::new(
            &self.root.join("repo"),
            &self.root.join("pappaya"),
            Path::new(env!("CARGO_BIN_EXE_pappaya-bench")),
            &self.root.join("scratch"),
        )
        .expect("a host")
        .with_hyperfine(&self.root.join("hyperfine"))
    }

    fn clock(&self) -> Duration {
        read_clock(&self.root.join("clock"))
    }

    fn bench(&self) -> Steady {
        steady(self.host())
    }

    fn warmups(&self) -> Vec<usize> {
        fs::read_to_string(self.root.join("warmups.log"))
            .unwrap_or_default()
            .lines()
            .map(|line| line.parse().expect("a warm-up count"))
            .collect()
    }

    fn logged(&self, log: &str) -> Vec<usize> {
        fs::read_to_string(self.root.join(log))
            .unwrap_or_default()
            .lines()
            .map(|line| line.trim().parse().expect("a count"))
            .collect()
    }

    fn events(&self) -> Vec<String> {
        fs::read_to_string(self.root.join("events.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.root.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn steady(host: Host) -> Steady {
    Steady { host }
}

fn read_clock(clock: &Path) -> Duration {
    let micros = fs::read_to_string(clock).expect("the fake clock is read");
    Duration::from_micros(
        micros
            .trim()
            .parse()
            .expect("the fake clock is in microseconds"),
    )
}

fn fake_stopwatch(clock: PathBuf) -> impl Fn() -> Duration + Send + Sync + 'static {
    move || read_clock(&clock)
}

fn script(file: &Path, text: &str) {
    let status = Command::new("/bin/sh")
        .args(["-c", "printf '%s' \"$1\" > \"$2\"", "write"])
        .arg(text)
        .arg(file)
        .stdin(Stdio::null())
        .status()
        .expect("a shell starts to write the script");
    assert!(
        status.success(),
        "{} was not written: {status}",
        file.display()
    );
    fs::set_permissions(file, fs::Permissions::from_mode(0o755)).expect("executable");
}

fn build_row(cache: &str) -> Row {
    parse_row(
        &format!("build/hello-{cache}"),
        &format!(
            "program: hello.papx\ninput: none\ncommand: pappaya build {{program}} -o {{work}}/hello\nunit: ms\ncache: {cache}\n"
        ),
    )
    .expect("a valid row")
}

fn passes(verdict: &Verdict) -> bool {
    matches!(verdict, Verdict::Passed(_))
}

#[test]
fn a_cold_row_builds_with_an_empty_cache_every_time() {
    let fixture = Fixture::new("cold");
    let mut bench = fixture.bench();
    let record = settle(&build_row("cold"), &mut bench);
    assert!(passes(&record.attempts[0].verdict), "{record:?}");
    let warmups = fixture.warmups();
    assert_eq!(warmups, vec![QUICK_WARMUPS; BATCHES]);
    assert_eq!(UNTIMED_RUNS, 2);
    assert_eq!(
        fixture.calls(),
        vec!["empty"; UNTIMED_RUNS + warmups.iter().sum::<usize>() + TIMED_RUNS]
    );
}

#[test]
fn a_warm_row_starts_empty_and_the_warm_ups_fill_its_cache() {
    let fixture = Fixture::new("warm");
    let mut bench = fixture.bench();
    let record = settle(&build_row("warm"), &mut bench);
    assert!(passes(&record.attempts[0].verdict), "{record:?}");
    let warmups = fixture.warmups();
    assert_eq!(warmups, vec![QUICK_WARMUPS; BATCHES]);
    let mut wanted = vec!["empty", "filled", "empty"];
    wanted.extend(vec![
        "filled";
        warmups.iter().sum::<usize>() + TIMED_RUNS - 1
    ]);
    assert_eq!(fixture.calls(), wanted);
}

fn command_row(command: &str) -> Row {
    parse_row(
        &format!("run/{command}"),
        &format!(
            "program: hello.papx\ninput: none\ncommand: pappaya {command} {{program}}\nunit: ms\n"
        ),
    )
    .expect("a valid row")
}

fn warmups_recorded(record: &Record) -> Vec<usize> {
    record
        .attempts
        .iter()
        .filter_map(|attempt| match &attempt.observation {
            Some(Observation::Command(timing)) => Some(timing.warmups),
            _ => None,
        })
        .collect()
}

#[test]
fn a_quick_command_is_warmed_up_more_than_three_times() {
    let fixture = Fixture::new("quick");
    let mut bench = fixture.bench();
    let record = settle(&command_row("quick"), &mut bench);
    assert!(passes(&record.attempts[0].verdict), "{record:?}");
    assert_eq!(fixture.clock(), 2 * QUICK);
    assert_eq!(fixture.warmups(), vec![QUICK_WARMUPS; BATCHES]);
    assert_eq!(warmups_recorded(&record), vec![QUICK_WARMUPS]);
}

#[test]
fn a_slow_first_run_like_a_new_binary_s_first_launch_does_not_set_the_pace() {
    let fixture = Fixture::new("slow-first");
    let mut bench = fixture.bench();
    let record = settle(&command_row("slow-first"), &mut bench);
    assert!(passes(&record.attempts[0].verdict), "{record:?}");
    assert_eq!(fixture.clock(), SLOW + QUICK);
    assert_eq!(fixture.warmups(), vec![QUICK_WARMUPS; BATCHES]);
    assert_eq!(warmups_recorded(&record), vec![QUICK_WARMUPS]);
}

#[test]
fn a_command_whose_untimed_runs_take_half_a_second_gets_three_warm_ups() {
    let fixture = Fixture::new("slow-untimed");
    let mut bench = fixture.bench();
    let record = settle(&command_row("slow-untimed"), &mut bench);
    assert!(passes(&record.attempts[0].verdict), "{record:?}");
    assert_eq!(fixture.clock(), 2 * SLOW);
    assert_eq!(fixture.warmups(), vec![MIN_WARMUP_RUNS; BATCHES]);
    assert_eq!(warmups_recorded(&record), vec![MIN_WARMUP_RUNS]);
}

#[test]
fn a_host_with_no_stopwatch_set_times_its_untimed_runs_by_the_real_clock() {
    let fixture = Fixture::new("real-clock");
    let mut bench = steady(fixture.real_clock_host());
    let record = settle(&command_row("sleepy"), &mut bench);
    assert!(passes(&record.attempts[0].verdict), "{record:?}");
    assert_eq!(fixture.warmups(), vec![MIN_WARMUP_RUNS; BATCHES]);
    assert_eq!(warmups_recorded(&record), vec![MIN_WARMUP_RUNS]);
}

#[test]
fn a_timed_run_with_the_wrong_exit_status_fails_the_row() {
    let fixture = Fixture::new("status");
    let mut bench = fixture.bench();
    let row = parse_row(
        "check/three",
        "program: hello.papx\ninput: none\ncommand: pappaya check {program}\nunit: ms\nstatus: 3\n",
    )
    .expect("a valid row");
    let record = settle(&row, &mut bench);
    assert_eq!(record.attempts.len(), 1);
    assert_eq!(
        record.attempts[0].verdict,
        Verdict::Failed("a timed run exited with 0, not 3".to_string())
    );
}

const LINES_ROW: &str = "program: hello.papx\ninput: 40 lines, each its line number\ncommand: pappaya lines {program}\nunit: ns per operation\noperations per line: 1\ncheck: the sum of the line numbers\ncache: cold\n";

fn operation_warmups(record: &Record) -> Vec<[usize; 2]> {
    record
        .attempts
        .iter()
        .filter_map(|attempt| match &attempt.observation {
            Some(Observation::Operation { single, double, .. }) => {
                Some([single.warmups, double.warmups])
            }
            _ => None,
        })
        .collect()
}

#[test]
fn every_untimed_run_of_a_cold_operation_row_starts_with_an_empty_cache() {
    let fixture = Fixture::new("lines-cold");
    let mut bench = fixture.bench();
    let row = parse_row("native/lines-cold", LINES_ROW).expect("a valid row");
    let record = settle(&row, &mut bench);
    assert!(passes(&record.attempts[0].verdict), "{record:?}");
    let warmups = fixture.warmups();
    assert_eq!(
        fixture.calls(),
        vec!["empty"; 2 * UNTIMED_RUNS + warmups.iter().sum::<usize>() + 2 * TIMED_RUNS]
    );
}

#[test]
fn a_quick_size_and_a_slow_size_of_one_operation_row_each_get_their_own_warm_ups() {
    let fixture = Fixture::new("lines-paces");
    let mut bench = fixture.bench();
    let row = parse_row("native/lines-paces", LINES_ROW).expect("a valid row");
    let record = settle(&row, &mut bench);
    assert!(passes(&record.attempts[0].verdict), "{record:?}");
    assert_eq!(fixture.clock(), 2 * QUICK + 2 * SLOW);
    assert_eq!(
        fixture.warmups(),
        [QUICK_WARMUPS, MIN_WARMUP_RUNS].repeat(BATCHES)
    );
    assert_eq!(
        operation_warmups(&record),
        vec![[QUICK_WARMUPS, MIN_WARMUP_RUNS]]
    );
}

#[test]
fn an_operation_row_times_its_two_sizes_in_turn_two_runs_at_a_time() {
    let fixture = Fixture::new("lines-turns");
    let mut bench = fixture.bench();
    let row = parse_row("native/lines-turns", LINES_ROW).expect("a valid row");
    let record = settle(&row, &mut bench);
    assert!(passes(&record.attempts[0].verdict), "{record:?}");
    assert_eq!(fixture.logged("inputs.log"), [40, 80].repeat(BATCHES));
    assert_eq!(
        fixture.logged("runs.log"),
        vec![RUNS_PER_BATCH; 2 * BATCHES]
    );
}

#[test]
fn the_ten_timed_runs_are_five_batches_of_two() {
    let fixture = Fixture::new("batches");
    let mut bench = fixture.bench();
    let record = settle(&command_row("quick"), &mut bench);
    assert!(passes(&record.attempts[0].verdict), "{record:?}");
    assert_eq!(fixture.logged("runs.log"), vec![RUNS_PER_BATCH; BATCHES]);
    let Some(Observation::Command(timing)) = &record.attempts[0].observation else {
        panic!("a command timing: {record:?}");
    };
    assert_eq!((timing.runs, timing.batches), (TIMED_RUNS, BATCHES));
}

#[test]
fn one_slow_batch_makes_a_row_noisy_though_each_batch_alone_is_steady() {
    let fixture = Fixture::new("slow-batch");
    fs::write(
        fixture.root.join("batch-times"),
        "0.0100\n0.0100\n0.0115\n0.0100\n0.0100\n".repeat(4),
    )
    .expect("the times of each batch");
    let mut bench = fixture.bench();
    let record = settle(&command_row("quick"), &mut bench);
    let Some(Observation::Command(timing)) = &record.attempts[0].observation else {
        panic!("a command timing: {record:?}");
    };
    assert_eq!(
        (timing.median, timing.min, timing.max),
        (0.01, 0.01, 0.0115)
    );
    assert!(
        matches!(
            record.attempts[0].verdict,
            Verdict::Rejected(Rejection::Noisy(spread)) if (spread - 0.15).abs() < 1e-9
        ),
        "{record:?}"
    );
}

const SIZE_ROW: &str =
    "program: hello.papx\ninput: none\ncommand: pappaya build {program} -o {binary}\nunit: bytes\n";

#[test]
fn a_growth_row_checks_both_depths_before_timing_them_in_turn_two_runs_at_a_time() {
    let fixture = Fixture::new("growth");
    let mut bench = fixture.bench();
    let row = parse_row(
        "check/nest",
        "program: nested negatives, 2 and 4 deep\ninput: none\ncommand: pappaya nest {program}\nunit: times\n",
    )
    .expect("a valid row");
    let record = settle(&row, &mut bench);
    assert_eq!(record.attempts.len(), 1, "{record:?}");
    assert!(passes(&record.attempts[0].verdict), "{record:?}");
    let mut wanted = vec![
        "untimed nested-2.pap",
        "untimed nested-2.pap",
        "untimed nested-4.pap",
        "untimed nested-4.pap",
    ];
    wanted.extend(["batch nested-2.pap", "batch nested-4.pap"].repeat(BATCHES));
    assert_eq!(fixture.events(), wanted);
    assert_eq!(
        fixture.logged("runs.log"),
        vec![RUNS_PER_BATCH; 2 * BATCHES]
    );
    assert_eq!(fixture.warmups(), vec![MIN_WARMUP_RUNS; 2 * BATCHES]);
    let Some(Observation::Growth { shallow, deep }) = &record.attempts[0].observation else {
        panic!("a growth observation: {record:?}");
    };
    assert_eq!((shallow.depth, deep.depth), (2, 4));
    for timing in [shallow.timing, deep.timing] {
        assert_eq!(
            (timing.runs, timing.batches, timing.warmups),
            (TIMED_RUNS, BATCHES, MIN_WARMUP_RUNS)
        );
    }
}

#[test]
fn a_scaling_row_checks_each_size_before_timing_them_in_turn_two_runs_at_a_time() {
    let fixture = Fixture::new("scaling");
    let mut bench = fixture.bench();
    let row = parse_row(
        "run/sized",
        "program: hello.papx\ninput: none\nsizes: 1 2 3\ncommand: pappaya sized {size}\nunit: times\n",
    )
    .expect("a valid row");
    let record = settle(&row, &mut bench);
    assert_eq!(record.attempts.len(), 1, "{record:?}");
    assert_eq!(record.attempts[0].verdict, Verdict::Passed(1.0));
    let mut wanted = vec![
        "untimed 1",
        "untimed 1",
        "untimed 2",
        "untimed 2",
        "untimed 3",
        "untimed 3",
    ];
    wanted.extend(
        [
            "batch pappaya sized 1",
            "batch pappaya sized 2",
            "batch pappaya sized 3",
        ]
        .repeat(BATCHES),
    );
    assert_eq!(fixture.events(), wanted);
    assert_eq!(
        fixture.logged("runs.log"),
        vec![RUNS_PER_BATCH; 3 * BATCHES]
    );
    let Some(Observation::Scaling(sizes)) = &record.attempts[0].observation else {
        panic!("a scaling observation: {record:?}");
    };
    assert_eq!(
        sizes.iter().map(|sized| sized.size).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    for sized in sizes {
        assert_eq!(
            (sized.timing.runs, sized.timing.batches),
            (TIMED_RUNS, BATCHES)
        );
    }
}

#[test]
fn a_row_with_a_fixed_timing_is_one_hyperfine_call_with_exactly_its_warm_ups_and_runs() {
    let fixture = Fixture::new("fixed");
    let mut bench = fixture.bench();
    let row = parse_row(
        "run/fixed",
        "program: hello.papx\ninput: none\ncommand: pappaya sized {program}\nunit: ms\ntiming: 3 warm-ups, 10 runs\n",
    )
    .expect("a valid row");
    let record = settle(&row, &mut bench);
    assert!(passes(&record.attempts[0].verdict), "{record:?}");
    assert_eq!(fixture.logged("runs.log"), [10]);
    assert_eq!(fixture.warmups(), [3]);
    assert_eq!(fixture.events().len(), 1, "no untimed runs");
    let Some(Observation::Command(timing)) = &record.attempts[0].observation else {
        panic!("a command timing: {record:?}");
    };
    assert_eq!((timing.runs, timing.batches, timing.warmups), (10, 1, 3));
}

fn single_failure(fixture: &Fixture) -> Record {
    let mut bench = fixture.bench();
    let record = settle(&command_row("slow-untimed"), &mut bench);
    assert_eq!(record.attempts.len(), 1, "{record:?}");
    record
}

#[test]
fn a_batch_whose_report_hyperfine_did_not_write_fails_the_row_rather_than_reusing_the_last() {
    let fixture = Fixture::new("export-once");
    fs::write(fixture.root.join("export-once"), "").expect("a flag");
    let record = single_failure(&fixture);
    assert!(
        matches!(
            &record.attempts[0].verdict,
            Verdict::Failed(reason) if reason.starts_with("cannot read hyperfine's report ")
        ),
        "{record:?}"
    );
    assert_eq!(fixture.warmups().len(), 2);
}

#[test]
fn a_batch_with_too_few_or_too_many_timed_runs_fails_the_row() {
    for reported in [1, 3] {
        let fixture = Fixture::new(&format!("reported-{reported}"));
        fs::write(fixture.root.join("reported-runs"), reported.to_string()).expect("a count");
        let record = single_failure(&fixture);
        assert_eq!(
            record.attempts[0].verdict,
            Verdict::Failed(format!(
                "a batch's report gives {reported} timed runs, not {RUNS_PER_BATCH}"
            ))
        );
        assert_eq!(fixture.warmups().len(), 1);
    }
}

#[test]
fn a_batch_with_a_time_of_zero_fails_the_row() {
    let fixture = Fixture::new("zero-time");
    fs::write(fixture.root.join("batch-times"), "0\n".repeat(BATCHES)).expect("the times");
    let record = single_failure(&fixture);
    assert_eq!(
        record.attempts[0].verdict,
        Verdict::Failed(
            "hyperfine gave a time that is not a number of seconds above zero".to_string()
        )
    );
    assert_eq!(fixture.warmups().len(), 1);
}

fn bench_run(fixture: &Fixture, args: &[&str]) -> std::process::Output {
    fs::create_dir_all(fixture.root.join("repo/rows/size")).expect("a rows folder");
    fs::write(fixture.root.join("repo/rows/size/hello.row"), SIZE_ROW).expect("a row");
    Command::new(env!("CARGO_BIN_EXE_pappaya-bench"))
        .arg("run")
        .args(args)
        .arg("--hyperfine")
        .arg(fixture.root.join("hyperfine"))
        .current_dir(fixture.root.join("repo"))
        .output()
        .expect("pappaya-bench runs")
}

fn git(repo: &Path, args: &[&str]) {
    let done = Command::new("git")
        .args([
            "-c",
            "user.name=bench",
            "-c",
            "user.email=bench@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=",
        ])
        .args(args)
        .current_dir(repo)
        .output()
        .expect("git runs");
    assert!(done.status.success(), "git {args:?}: {done:?}");
}

#[test]
fn a_run_into_the_repository_s_own_results_folder_still_names_a_clean_tree() {
    let fixture = Fixture::new("clean");
    let repo = fixture.root.join("repo");
    fs::create_dir_all(repo.join("rows/size")).expect("a rows folder");
    fs::write(repo.join("rows/size/hello.row"), SIZE_ROW).expect("a row");
    fs::create_dir_all(repo.join("bench/results")).expect("a results folder");
    fs::write(repo.join("bench/results/README.md"), "results\n").expect("a readme");
    git(&repo, &["init", "--quiet"]);
    git(&repo, &["add", "--all"]);
    git(&repo, &["commit", "--quiet", "--message", "fixture"]);
    let run = bench_run(&fixture, &["--rows", "rows", "--pappaya", "../pappaya"]);
    assert_eq!(run.status.code(), Some(0), "{run:?}");
    let written: Vec<PathBuf> = fs::read_dir(repo.join("bench/results"))
        .expect("the results folder")
        .map(|entry| entry.expect("an entry").path())
        .filter(|file| file.extension().is_some_and(|e| e == "txt"))
        .collect();
    assert_eq!(written.len(), 1, "{written:?}");
    let text = fs::read_to_string(&written[0]).expect("the results");
    let commit = text
        .lines()
        .find(|line| line.starts_with("commit: "))
        .expect("a commit line");
    assert!(commit.ends_with(" (clean tree)"), "{commit}");
}

#[test]
fn a_relative_pappaya_path_still_runs_from_the_row_folder() {
    let fixture = Fixture::new("relative");
    let run = bench_run(
        &fixture,
        &[
            "--rows",
            "rows",
            "--out",
            "new.txt",
            "--pappaya",
            "../pappaya",
        ],
    );
    assert_eq!(run.status.code(), Some(0), "{run:?}");
    let written = fs::read_to_string(fixture.root.join("repo/new.txt")).expect("the results");
    assert!(written.contains("\nrow size/hello\n"), "{written}");
    assert!(written.contains("\nvalue: 17 bytes\n"), "{written}");
}

#[test]
fn a_comparison_file_survives_an_output_path_that_names_it() {
    let fixture = Fixture::new("clash");
    let stored = "Pappaya speed and size baseline\n\nrow size/hello\nattempt 1: load 0.50; 17 bytes; passed\nvalue: 17 bytes\n";
    let old = fixture.root.join("repo/old.txt");
    fs::write(&old, stored).expect("a stored results file");
    let run = bench_run(
        &fixture,
        &[
            "--rows",
            "rows",
            "--out",
            "old.txt",
            "--compare",
            "old.txt",
            "--pappaya",
            "../pappaya",
        ],
    );
    assert_eq!(run.status.code(), Some(1), "{run:?}");
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("will not overwrite"),
        "{run:?}"
    );
    assert_eq!(fs::read_to_string(&old).ok().as_deref(), Some(stored));
    assert!(fixture.calls().is_empty(), "nothing was measured");
}

#[test]
fn two_row_folders_naming_one_row_are_refused() {
    let fixture = Fixture::new("twice");
    let run = bench_run(
        &fixture,
        &[
            "--rows",
            "rows",
            "--rows",
            "rows",
            "--out",
            "new.txt",
            "--pappaya",
            "../pappaya",
        ],
    );
    assert_eq!(run.status.code(), Some(1), "{run:?}");
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("size/hello is named twice"),
        "{run:?}"
    );
    assert!(!fixture.root.join("repo/new.txt").exists());
}

#[test]
fn each_host_makes_a_new_scratch_folder_and_leaves_an_existing_one_alone() {
    let fixture = Fixture::new("scratch");
    let taken = fixture
        .root
        .join("scratch")
        .join(format!("pappaya-bench-{}-0", std::process::id()));
    fs::create_dir_all(&taken).expect("a folder someone else made");
    fs::write(taken.join("keep"), "mine").expect("a file in it");
    let first = fixture.host();
    let second = fixture.host();
    assert_ne!(first.work(), second.work());
    assert_ne!(first.work(), taken.as_path());
    assert_eq!(
        fs::read_to_string(taken.join("keep")).ok().as_deref(),
        Some("mine")
    );
}

#[test]
fn only_a_folder_inside_a_run_is_emptied() {
    let fixture = Fixture::new("owned");
    let outside = fixture.root.join("repo");
    assert!(empty_folder(&outside).is_err());
    assert!(outside.join("hello.papx").is_file());
    let refused = Command::new(env!("CARGO_BIN_EXE_pappaya-bench"))
        .arg("empty-folder")
        .arg(&outside)
        .output()
        .expect("pappaya-bench runs");
    assert_eq!(refused.status.code(), Some(1), "{refused:?}");
    assert!(outside.join("hello.papx").is_file());
    let host = fixture.host();
    let inside = host.work().join("rows/x/cache");
    fs::create_dir_all(&inside).expect("a cache in the run");
    fs::write(inside.join("runtime"), "").expect("a file in it");
    assert_eq!(empty_folder(&inside), Ok(()));
    assert_eq!(fs::read_dir(&inside).map(|d| d.count()).ok(), Some(0));
    assert!(empty_folder(host.work()).is_err());
}

fn canary(folder: &Path) -> PathBuf {
    fs::create_dir_all(folder).expect("a folder outside the run");
    let file = folder.join("canary");
    fs::write(&file, "still here").expect("a canary");
    file
}

fn refused_both_ways(escape: &Path, canary: &Path) {
    assert!(empty_folder(escape).is_err(), "{}", escape.display());
    assert!(canary.is_file(), "{}", escape.display());
    let refused = Command::new(env!("CARGO_BIN_EXE_pappaya-bench"))
        .arg("empty-folder")
        .arg(escape)
        .output()
        .expect("pappaya-bench runs");
    assert_eq!(refused.status.code(), Some(1), "{refused:?}");
    assert!(canary.is_file(), "{}", escape.display());
}

#[test]
fn a_folder_reached_through_dot_dot_or_a_link_out_of_the_run_is_left_alone() {
    let fixture = Fixture::new("escape");
    let host = fixture.host();
    fs::create_dir_all(host.work().join("sub")).expect("a folder in the run");
    let above = canary(&fixture.root.join("scratch/victim"));
    refused_both_ways(&host.work().join("sub/../../victim"), &above);
    let outside = fixture.root.join("outside");
    let linked = canary(&outside.join("child"));
    std::os::unix::fs::symlink(&outside, host.work().join("link")).expect("a link out of the run");
    refused_both_ways(&host.work().join("link/child"), &linked);
    refused_both_ways(&host.work().join("link"), &linked);
    refused_both_ways(
        &host.work().join("sub/.."),
        &host.work().join(".pappaya-bench-run"),
    );
    fs::write(host.work().join("sub/kept"), "").expect("a file in the run");
    assert_eq!(empty_folder(&host.work().join("other/../sub")), Ok(()));
    assert_eq!(
        fs::read_dir(host.work().join("sub"))
            .map(|d| d.count())
            .ok(),
        Some(0)
    );
}
