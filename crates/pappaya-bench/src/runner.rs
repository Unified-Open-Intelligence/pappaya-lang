use crate::judge::{MORE_ATTEMPTS, Observation, Verdict, judge, judge_load};
use crate::row::Row;

pub trait Bench {
    fn load(&mut self) -> f64;
    fn measure(&mut self, row: &Row) -> Result<Observation, String>;
    fn pause(&mut self);
}

#[derive(Clone, Debug, PartialEq)]
pub struct Attempt {
    pub load: f64,
    pub observation: Option<Observation>,
    pub verdict: Verdict,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub row: Row,
    pub attempts: Vec<Attempt>,
}

impl Record {
    pub fn value(&self) -> Option<f64> {
        self.attempts
            .iter()
            .find_map(|attempt| match attempt.verdict {
                Verdict::Passed(value) => Some(value),
                _ => None,
            })
    }
}

pub fn attempt(row: &Row, bench: &mut impl Bench) -> Attempt {
    let load = bench.load();
    if let Some(rejection) = judge_load(row, load) {
        return Attempt {
            load,
            observation: None,
            verdict: Verdict::Rejected(rejection),
        };
    }
    match bench.measure(row) {
        Ok(observation) => Attempt {
            load,
            verdict: judge(row, &observation),
            observation: Some(observation),
        },
        Err(reason) => Attempt {
            load,
            observation: None,
            verdict: Verdict::Failed(reason),
        },
    }
}

pub fn settle(row: &Row, bench: &mut impl Bench) -> Record {
    let mut attempts: Vec<Attempt> = Vec::new();
    while attempts.len() <= MORE_ATTEMPTS {
        if !attempts.is_empty() {
            bench.pause();
        }
        let next = attempt(row, bench);
        let retried = next.verdict.retried();
        attempts.push(next);
        if !retried {
            break;
        }
    }
    Record {
        row: row.clone(),
        attempts,
    }
}
