use crate::judge::{
    BATCHES, LOAD_LIMIT, MAX_WARMUP_RUNS, MIN_WARMUP_RUNS, MORE_ATTEMPTS, NOISE_LIMIT, Observation,
    PAUSE_SECONDS, RUNS_PER_BATCH, SLOWER_LIMIT, TIMED_RUNS, Timing, UNTIMED_RUNS, Verdict,
    WARMUP_TIME, WORK_FACTOR,
};
use crate::row::Unit;
use crate::runner::{Attempt, Record};
use std::collections::{BTreeMap, BTreeSet};

pub const TITLE: &str = "Pappaya speed and size baseline";
const ROW_PREFIX: &str = "row ";
const VALUE_PREFIX: &str = "value: ";
const BAR_PREFIX: &str = "bar: ";
const MILLISECONDS_PER_SECOND: f64 = 1e3;

#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    pub commit: String,
    pub machine: String,
    pub target: String,
    pub system: String,
    pub rustc: String,
    pub hyperfine: String,
    pub started: String,
    pub load_at_start: [f64; 3],
    pub load_at_end: [f64; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Measured { amount: f64, unit: Unit },
    Rejected(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    pub name: String,
    pub text: String,
    pub flagged: bool,
}

pub fn amount(value: f64) -> String {
    if value >= 100.0 {
        format!("{value:.1}")
    } else if value >= 10.0 {
        format!("{value:.2}")
    } else {
        format!("{value:.3}")
    }
}

fn exact(value: f64, unit: Unit) -> String {
    format!("{value} {}", unit.name())
}

fn loads(loads: &[f64; 3]) -> String {
    format!("{:.2} {:.2} {:.2}", loads[0], loads[1], loads[2])
}

pub fn render(header: &Header, records: &[Record]) -> String {
    let mut text = format!(
        "{TITLE}
commit: {}
machine: {}
target: {}
system: {}
rustc: {}
hyperfine: {}
started: {}
load averages at start: {}
load averages at end: {}
rules: hyperfine -N; {TIMED_RUNS} timed runs, taken {RUNS_PER_BATCH} at a time in {BATCHES} batches, each batch after as many warm-ups as fill {} s at the pace of the faster of {UNTIMED_RUNS} untimed runs (at least {MIN_WARMUP_RUNS}, at most {MAX_WARMUP_RUNS}); the two sizes of a row in ns per operation, or in times with no sizes line, are timed in turn; a timed row is not measured above load {LOAD_LIMIT:.2}, is noisy when (max - min) / median of its {TIMED_RUNS} timed runs is above {:.0}%, shows no work when t(2N) is under {WORK_FACTOR} times t(N); a row with sizes times them in turn and its value is the largest median of a size over the median of the size before; a row with a timing line is timed once, with exactly its warm-ups and runs and no untimed runs; and a timed row is rerun after a {PAUSE_SECONDS} s pause at most {MORE_ATTEMPTS} more times
",
        header.commit,
        header.machine,
        header.target,
        header.system,
        header.rustc,
        header.hyperfine,
        header.started,
        loads(&header.load_at_start),
        loads(&header.load_at_end),
        WARMUP_TIME.as_secs(),
        NOISE_LIMIT * 100.0,
    );
    for record in records {
        text.push('\n');
        text.push_str(&render_record(record));
    }
    text
}

pub fn render_record(record: &Record) -> String {
    let mut text = format!("{ROW_PREFIX}{}\n", record.row.name);
    for (index, attempt) in record.attempts.iter().enumerate() {
        text.push_str(&format!(
            "attempt {}: {}\n",
            index + 1,
            render_attempt(attempt)
        ));
    }
    text.push_str(&format!("{VALUE_PREFIX}{}\n", render_value(record)));
    if let Some(bar) = record.row.bar {
        text.push_str(&format!("{BAR_PREFIX}{}\n", render_bar(record, bar)));
    }
    text
}

fn render_bar(record: &Record, bar: f64) -> String {
    let judged = match record.value() {
        Some(value) if value < bar => "met",
        Some(_) => "missed",
        None => "not judged: the row has no value",
    };
    format!("under {}, {judged}", exact(bar, record.row.unit))
}

fn render_attempt(attempt: &Attempt) -> String {
    let mut parts = vec![format!("load {:.2}", attempt.load)];
    if let Some(observation) = &attempt.observation {
        parts.push(render_observation(observation));
    }
    parts.push(match &attempt.verdict {
        Verdict::Passed(_) => "passed".to_string(),
        Verdict::Rejected(rejection) => rejection.to_string(),
        Verdict::Failed(reason) => format!("failed: {reason}"),
    });
    parts.join("; ")
}

fn render_timing(timing: &Timing) -> String {
    let ms = |seconds: f64| amount(seconds * MILLISECONDS_PER_SECOND);
    format!(
        "median {} ms, min {} ms, max {} ms, standard deviation {} ms, {} runs in {} batches, each after {} warm-ups",
        ms(timing.median),
        ms(timing.min),
        ms(timing.max),
        ms(timing.deviation),
        timing.runs,
        timing.batches,
        timing.warmups
    )
}

fn render_observation(observation: &Observation) -> String {
    match observation {
        Observation::Command(timing) => render_timing(timing),
        Observation::Operation {
            lines,
            single,
            double,
        } => format!(
            "{lines} lines: {}; {} lines: {}",
            render_timing(single),
            lines * 2,
            render_timing(double)
        ),
        Observation::Growth { shallow, deep } => format!(
            "{} deep: {}; {} deep: {}",
            shallow.depth,
            render_timing(&shallow.timing),
            deep.depth,
            render_timing(&deep.timing)
        ),
        Observation::Scaling(sizes) => sizes
            .iter()
            .map(|sized| format!("size {}: {}", sized.size, render_timing(&sized.timing)))
            .collect::<Vec<_>>()
            .join("; "),
        Observation::Size(bytes) => format!("{bytes} bytes"),
    }
}

fn render_value(record: &Record) -> String {
    if let Some(value) = record.value() {
        return exact(value, record.row.unit);
    }
    match record.attempts.last().map(|attempt| &attempt.verdict) {
        Some(Verdict::Rejected(rejection)) => format!("rejected, not to be cited ({rejection})"),
        _ => "failed, not to be cited".to_string(),
    }
}

pub fn values(text: &str) -> Result<BTreeMap<String, Value>, String> {
    if text.lines().next() != Some(TITLE) {
        return Err(format!("a results file starts with `{TITLE}`"));
    }
    let mut found = BTreeMap::new();
    let mut row: Option<String> = None;
    for line in text.lines() {
        if let Some(name) = line.strip_prefix(ROW_PREFIX) {
            if found.contains_key(name) || row.as_deref() == Some(name) {
                return Err(format!("row {name} appears more than once"));
            }
            row = Some(name.to_string());
        } else if let Some(value) = line.strip_prefix(VALUE_PREFIX) {
            let name = row
                .take()
                .ok_or_else(|| format!("`{line}` comes before any row"))?;
            found.insert(name, parse_value(value)?);
        }
    }
    Ok(found)
}

fn parse_value(text: &str) -> Result<Value, String> {
    if text.starts_with("rejected") || text.starts_with("failed") {
        return Ok(Value::Rejected(text.to_string()));
    }
    let (number, unit) = text
        .split_once(' ')
        .ok_or_else(|| format!("`{text}` is not a value and a unit"))?;
    let amount: f64 = number
        .parse()
        .map_err(|_| format!("`{number}` is not a number"))?;
    if !amount.is_finite() || amount <= 0.0 {
        return Err(format!("`{number}` is not a finite number above zero"));
    }
    Ok(Value::Measured {
        amount,
        unit: Unit::parse(unit).ok_or_else(|| format!("unknown unit `{unit}`"))?,
    })
}

pub fn compare(old: &BTreeMap<String, Value>, new: &BTreeMap<String, Value>) -> Vec<Comparison> {
    let names: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    names
        .into_iter()
        .map(|name| compare_one(name, old.get(name), new.get(name)))
        .collect()
}

fn compare_one(name: &str, old: Option<&Value>, new: Option<&Value>) -> Comparison {
    let not_compared = |why: &str| Comparison {
        name: name.to_string(),
        text: format!("not compared ({why})"),
        flagged: false,
    };
    match (old, new) {
        (_, None) => not_compared("not in the new results"),
        (None, _) => not_compared("not in the old results"),
        (_, Some(Value::Rejected(_))) => not_compared("rejected in the new results"),
        (Some(Value::Rejected(_)), _) => not_compared("rejected in the old results"),
        (
            Some(Value::Measured {
                amount: before,
                unit: old_unit,
            }),
            Some(Value::Measured { amount: now, unit }),
        ) => {
            if old_unit != unit {
                return not_compared("the unit changed");
            }
            change(name, *before, *now, *unit)
        }
    }
}

fn change(name: &str, before: f64, now: f64, unit: Unit) -> Comparison {
    let (worse, better) = match unit {
        Unit::Bytes => ("larger", "smaller"),
        _ => ("slower", "faster"),
    };
    let relative = (now - before) / before;
    let percent = relative.abs() * 100.0;
    let direction = if now > before {
        format!("{percent:.2}% {worse}")
    } else if now < before {
        format!("{percent:.2}% {better}")
    } else {
        "the same".to_string()
    };
    let flagged = relative > SLOWER_LIMIT;
    let mut text = format!(
        "{} against {}, {direction}",
        exact(now, unit),
        exact(before, unit)
    );
    if flagged {
        text.push_str(&format!(
            ", flagged: more than {:.0}% {worse}",
            SLOWER_LIMIT * 100.0
        ));
    }
    Comparison {
        name: name.to_string(),
        text,
        flagged,
    }
}

pub fn render_comparison(comparisons: &[Comparison]) -> String {
    comparisons
        .iter()
        .map(|comparison| format!("{}: {}\n", comparison.name, comparison.text))
        .collect()
}
