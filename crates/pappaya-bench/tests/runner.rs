use pappaya_bench::judge::{Observation, Rejection, Timing, Verdict};
use pappaya_bench::row::{Row, parse_row};
use pappaya_bench::runner::{Bench, settle};
use std::collections::VecDeque;

struct Scripted {
    loads: VecDeque<f64>,
    observations: VecDeque<Result<Observation, String>>,
    loads_read: usize,
    pauses: usize,
    measured: usize,
}

impl Scripted {
    fn new(loads: &[f64], observations: Vec<Result<Observation, String>>) -> Scripted {
        Scripted {
            loads: loads.iter().copied().collect(),
            observations: observations.into(),
            loads_read: 0,
            pauses: 0,
            measured: 0,
        }
    }
}

impl Bench for Scripted {
    fn load(&mut self) -> f64 {
        self.loads_read += 1;
        self.loads.pop_front().unwrap_or(0.5)
    }

    fn measure(&mut self, _row: &Row) -> Result<Observation, String> {
        self.measured += 1;
        self.observations
            .pop_front()
            .expect("a scripted observation")
    }

    fn pause(&mut self) {
        self.pauses += 1;
    }
}

fn row() -> Row {
    parse_row(
        "native/hello",
        "program: bench/programs/hello.papx\ninput: none\ncommand: {binary}\nunit: ms\n",
    )
    .expect("valid")
}

fn command(median: f64, min: f64, max: f64) -> Result<Observation, String> {
    Ok(Observation::Command(Timing {
        median,
        min,
        max,
        deviation: 0.0,
        runs: 10,
        batches: 5,
        warmups: 3,
    }))
}

fn steady(median: f64) -> Result<Observation, String> {
    command(median, median * 0.99, median * 1.01)
}

fn noisy(median: f64) -> Result<Observation, String> {
    command(median, median * 0.8, median * 1.3)
}

#[test]
fn a_row_that_passes_first_is_measured_once() {
    let mut bench = Scripted::new(&[], vec![steady(0.002)]);
    let record = settle(&row(), &mut bench);
    assert_eq!(record.attempts.len(), 1);
    assert_eq!(record.value(), Some(2.0));
    assert_eq!(bench.pauses, 0);
}

#[test]
fn a_noisy_row_is_rerun_after_a_pause_and_keeps_every_attempt() {
    let mut bench = Scripted::new(&[], vec![noisy(0.002), noisy(0.002), steady(0.003)]);
    let record = settle(&row(), &mut bench);
    assert_eq!(record.attempts.len(), 3);
    assert_eq!(bench.pauses, 2);
    assert!(matches!(
        record.attempts[0].verdict,
        Verdict::Rejected(Rejection::Noisy(_))
    ));
    assert!(matches!(
        record.attempts[1].verdict,
        Verdict::Rejected(Rejection::Noisy(_))
    ));
    assert_eq!(record.value(), Some(3.0));
}

#[test]
fn a_row_rejected_four_times_stays_rejected() {
    let mut bench = Scripted::new(
        &[],
        vec![noisy(0.002), noisy(0.002), noisy(0.002), noisy(0.002)],
    );
    let record = settle(&row(), &mut bench);
    assert_eq!(record.attempts.len(), 4);
    assert_eq!(bench.pauses, 3);
    assert_eq!(record.value(), None);
}

#[test]
fn a_loaded_machine_is_not_measured_at_all() {
    let mut bench = Scripted::new(&[5.0, 2.5, 3.0, 1.0], vec![steady(0.002)]);
    let record = settle(&row(), &mut bench);
    assert_eq!((bench.loads_read, bench.pauses, bench.measured), (4, 3, 1));
    let rejected: Vec<(&Verdict, bool)> = record.attempts[..3]
        .iter()
        .map(|attempt| (&attempt.verdict, attempt.observation.is_none()))
        .collect();
    assert_eq!(
        rejected,
        [
            (&Verdict::Rejected(Rejection::Load(5.0)), true),
            (&Verdict::Rejected(Rejection::Load(2.5)), true),
            (&Verdict::Rejected(Rejection::Load(3.0)), true),
        ]
    );
    assert_eq!(record.attempts.len(), 4);
    assert_eq!(record.attempts[3].load, 1.0);
    assert_eq!(record.attempts[3].verdict, Verdict::Passed(2.0));
    assert!(matches!(
        record.attempts[3].observation,
        Some(Observation::Command(_))
    ));
}

#[test]
fn a_failed_row_is_not_rerun() {
    let mut bench = Scripted::new(&[], vec![Err("printed 7, expected 8".to_string())]);
    let record = settle(&row(), &mut bench);
    assert_eq!(record.attempts.len(), 1);
    assert_eq!(bench.pauses, 0);
    assert_eq!(
        record.attempts[0].verdict,
        Verdict::Failed("printed 7, expected 8".to_string())
    );
    assert_eq!(record.value(), None);
}
