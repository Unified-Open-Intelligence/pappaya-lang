use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::case::{Case, Class};

pub const INVENTORY_FILE: &str = "inventory.md";
const HEADER: &str = "| Class | Cases |";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tally {
    Class(Class),
    EveryRefusal,
    WithControl,
    EveryCase,
}

impl Tally {
    pub fn label(&self) -> String {
        match self {
            Tally::Class(Class::AcceptedFile) => "accepted, one `.pap` file".to_string(),
            Tally::Class(Class::AcceptedFolder) => "accepted, a folder of `.pap` files".to_string(),
            Tally::Class(Class::AcceptedStrict) => {
                "accepted, strict code first (`.papx`)".to_string()
            }
            Tally::Class(Class::Refused(code)) => format!("refused, `{code}`"),
            Tally::WithControl => "refused, with a control".to_string(),
            Tally::EveryRefusal => "refused, every code".to_string(),
            Tally::EveryCase => "every case".to_string(),
        }
    }

    fn of_label(label: &str) -> Option<Tally> {
        let fixed = [
            Tally::Class(Class::AcceptedFile),
            Tally::Class(Class::AcceptedFolder),
            Tally::Class(Class::AcceptedStrict),
            Tally::EveryRefusal,
            Tally::WithControl,
            Tally::EveryCase,
        ];
        fixed
            .into_iter()
            .find(|tally| tally.label() == label)
            .or_else(|| {
                label
                    .strip_prefix("refused, `")
                    .and_then(|rest| rest.strip_suffix('`'))
                    .map(|code| Tally::Class(Class::Refused(code.to_string())))
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub tally: Tally,
    pub held: usize,
    pub made: usize,
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: `{INVENTORY_FILE}` says {}, the cases make {}",
            self.tally.label(),
            self.held,
            self.made
        )
    }
}

pub fn tallies(cases: &[Case]) -> BTreeMap<Tally, usize> {
    let mut tallies = BTreeMap::from([
        (Tally::Class(Class::AcceptedFile), 0),
        (Tally::Class(Class::AcceptedFolder), 0),
        (Tally::Class(Class::AcceptedStrict), 0),
        (Tally::EveryRefusal, 0),
        (Tally::WithControl, 0),
        (Tally::EveryCase, cases.len()),
    ]);
    for case in cases {
        *tallies.entry(Tally::Class(case.class())).or_default() += 1;
        if case.refusal.is_some() {
            if case.has_control {
                *tallies.entry(Tally::WithControl).or_default() += 1;
            }
            *tallies.entry(Tally::EveryRefusal).or_default() += 1;
        }
    }
    tallies
}

pub fn inventory(cases: &[Case]) -> String {
    let mut text = format!(
        "# The English cases, counted by class\n\n\
         How many cases `spec/english-conformance/` holds in each class, read from their `.expect` files. \
         `just english-cases` writes this file; the tests of `crates/pappaya-cases` fail, naming the class, \
         when a case is added or removed and the file is not written again.\n\n\
         {HEADER}\n|---|---|\n"
    );
    for (tally, count) in tallies(cases) {
        text.push_str(&format!("| {} | {count} |\n", tally.label()));
    }
    text
}

fn held_tallies(text: &str) -> BTreeMap<Tally, usize> {
    text.lines()
        .skip_while(|line| *line != HEADER)
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .filter_map(|line| {
            let (label, count) = line.trim_matches('|').rsplit_once('|')?;
            Some((Tally::of_label(label.trim())?, count.trim().parse().ok()?))
        })
        .collect()
}

pub fn changed_tallies(held: &str, cases: &[Case]) -> Vec<Change> {
    let held = held_tallies(held);
    let made = tallies(cases);
    let every: BTreeSet<&Tally> = held.keys().chain(made.keys()).collect();
    every
        .into_iter()
        .map(|tally| Change {
            tally: tally.clone(),
            held: held.get(tally).copied().unwrap_or(0),
            made: made.get(tally).copied().unwrap_or(0),
        })
        .filter(|change| change.held != change.made)
        .collect()
}
