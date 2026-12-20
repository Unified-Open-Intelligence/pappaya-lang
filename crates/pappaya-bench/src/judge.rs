use crate::row::Row;
use std::fmt;
use std::time::Duration;

pub const LOAD_LIMIT: f64 = 2.0;
pub const NOISE_LIMIT: f64 = 0.10;
pub const WORK_FACTOR: f64 = 1.5;
pub const SLOWER_LIMIT: f64 = 0.05;
pub const MORE_ATTEMPTS: usize = 3;
pub const PAUSE_SECONDS: u64 = 60;
pub const MIN_WARMUP_RUNS: usize = 3;
pub const MAX_WARMUP_RUNS: usize = 2_000;
pub const WARMUP_TIME: Duration = Duration::from_secs(1);
pub const UNTIMED_RUNS: usize = 2;
pub const BATCHES: usize = 5;
pub const RUNS_PER_BATCH: usize = 2;
pub const TIMED_RUNS: usize = BATCHES * RUNS_PER_BATCH;

const MILLISECONDS_PER_SECOND: f64 = 1e3;
const NANOSECONDS_PER_SECOND: f64 = 1e9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    pub median: f64,
    pub min: f64,
    pub max: f64,
    pub deviation: f64,
    pub runs: usize,
    pub batches: usize,
    pub warmups: usize,
}

pub fn check_batch(times: &[f64]) -> Result<(), String> {
    check_runs(times, RUNS_PER_BATCH)
}

pub fn check_runs(times: &[f64], runs: usize) -> Result<(), String> {
    if times.len() != runs {
        return Err(format!(
            "a batch's report gives {} timed runs, not {runs}",
            times.len()
        ));
    }
    if times.iter().any(|time| !time.is_finite() || *time <= 0.0) {
        return Err("hyperfine gave a time that is not a number of seconds above zero".to_string());
    }
    Ok(())
}

impl Timing {
    pub fn of_batches(batches: &[Vec<f64>], warmups: usize) -> Result<Timing, String> {
        let mut times: Vec<f64> = batches.iter().flatten().copied().collect();
        if times.is_empty() {
            return Err("hyperfine timed no runs".to_string());
        }
        if times.iter().any(|time| !time.is_finite()) {
            return Err("hyperfine gave a time that is not a number of seconds".to_string());
        }
        times.sort_by(f64::total_cmp);
        let count = times.len();
        let middle = count / 2;
        let median = if count.is_multiple_of(2) {
            (times[middle - 1] + times[middle]) / 2.0
        } else {
            times[middle]
        };
        let mean = times.iter().sum::<f64>() / count as f64;
        let squares: f64 = times.iter().map(|time| (time - mean).powi(2)).sum();
        let deviation = if count > 1 {
            (squares / (count - 1) as f64).sqrt()
        } else {
            0.0
        };
        Ok(Timing {
            median,
            min: times[0],
            max: times[count - 1],
            deviation,
            runs: count,
            batches: batches.len(),
            warmups,
        })
    }

    pub fn spread(&self) -> f64 {
        (self.max - self.min) / self.median
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Depth {
    pub depth: usize,
    pub timing: Timing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sized {
    pub size: u64,
    pub timing: Timing,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Observation {
    Command(Timing),
    Operation {
        lines: u64,
        single: Timing,
        double: Timing,
    },
    Growth {
        shallow: Depth,
        deep: Depth,
    },
    Scaling(Vec<Sized>),
    Size(u64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rejection {
    Load(f64),
    Noisy(f64),
    WorkNotObserved(f64),
}

impl fmt::Display for Rejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Rejection::Load(load) => write!(f, "not measured: load {load:.2}"),
            Rejection::Noisy(spread) => write!(f, "noisy: spread {:.1}%", spread * 100.0),
            Rejection::WorkNotObserved(ratio) => {
                write!(f, "work not observed: t(2N) is {ratio:.2} times t(N)")
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Passed(f64),
    Rejected(Rejection),
    Failed(String),
}

impl Verdict {
    pub fn retried(&self) -> bool {
        matches!(self, Verdict::Rejected(_))
    }
}

pub fn warmup_runs(once: Duration) -> usize {
    let filling = (WARMUP_TIME.as_secs_f64() / once.as_secs_f64()).ceil();
    (filling as usize).clamp(MIN_WARMUP_RUNS, MAX_WARMUP_RUNS)
}

pub fn judge_load(row: &Row, load: f64) -> Option<Rejection> {
    (row.unit.is_timed() && load > LOAD_LIMIT).then_some(Rejection::Load(load))
}

pub fn judge(row: &Row, observation: &Observation) -> Verdict {
    let value = match observation {
        Observation::Size(bytes) => Ok(*bytes as f64),
        Observation::Command(timing) => {
            steady(&[timing]).map(|()| timing.median * MILLISECONDS_PER_SECOND)
        }
        Observation::Growth { shallow, deep } => steady(&[&shallow.timing, &deep.timing])
            .map(|()| deep.timing.median / shallow.timing.median),
        Observation::Scaling(sizes) => {
            let timings: Vec<&Timing> = sizes.iter().map(|sized| &sized.timing).collect();
            steady(&timings).map(|()| largest_step(sizes))
        }
        Observation::Operation {
            lines,
            single,
            double,
        } => per_operation(*lines, row.operations_per_line.unwrap_or(1), single, double)
            .and_then(|nanoseconds| steady(&[single, double]).map(|()| nanoseconds)),
    };
    match value {
        Ok(value) if value.is_finite() && value > 0.0 => Verdict::Passed(value),
        Ok(value) => Verdict::Failed(format!(
            "its value, {value} {}, is not a finite number above zero",
            row.unit.name()
        )),
        Err(rejection) => Verdict::Rejected(rejection),
    }
}

pub fn largest_step(sizes: &[Sized]) -> f64 {
    sizes
        .windows(2)
        .map(|pair| pair[1].timing.median / pair[0].timing.median)
        .fold(f64::NAN, f64::max)
}

fn steady(timings: &[&Timing]) -> Result<(), Rejection> {
    timings
        .iter()
        .map(|timing| timing.spread())
        .find(|spread| *spread > NOISE_LIMIT)
        .map_or(Ok(()), |spread| Err(Rejection::Noisy(spread)))
}

fn per_operation(
    lines: u64,
    operations_per_line: u64,
    single: &Timing,
    double: &Timing,
) -> Result<f64, Rejection> {
    let ratio = double.median / single.median;
    if ratio < WORK_FACTOR {
        return Err(Rejection::WorkNotObserved(ratio));
    }
    let operations = lines as f64 * operations_per_line as f64;
    Ok((double.median - single.median) / operations * NANOSECONDS_PER_SECOND)
}
