use std::cell::Cell;

use crate::lex::{Tok, lex, lex_bounds};
use crate::refusal::one_line;
use crate::text::{Sentence, collapse};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Put {
        after: usize,
        words: String,
    },
    Swap {
        from: usize,
        to: usize,
        words: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Candidate(pub Vec<Edit>);

impl Candidate {
    pub fn of(edit: Edit) -> Candidate {
        Candidate(vec![edit])
    }

    pub fn body(&self, sentence: &Sentence) -> Option<String> {
        let chars: Vec<char> = sentence.body.chars().collect();
        let (_, bounds) = lex_bounds(&sentence.body);
        let mut edits = self.0.clone();
        edits.sort_by_key(|edit| match edit {
            Edit::Put { after, .. } => (*after, 0),
            Edit::Swap { from, .. } => (*from, 1),
        });
        let mut out = String::new();
        let mut at = 0;
        for edit in &edits {
            match edit {
                Edit::Put { after, words } => {
                    let end = after.checked_sub(1).and_then(|last| bounds.get(last))?.1;
                    out.extend(chars.get(at..end)?);
                    out.push(' ');
                    out.push_str(words);
                    at = end;
                }
                Edit::Swap { from, to, words } => {
                    let start = bounds.get(*from)?.0;
                    let end = to.checked_sub(1).and_then(|last| bounds.get(last))?.1;
                    out.extend(chars.get(at..start)?);
                    out.push_str(&capitalised_at(words, start == 0 && starts_upper(&chars)));
                    at = end.max(start);
                }
            }
        }
        out.extend(chars.get(at..)?);
        Some(out)
    }
}

fn starts_upper(chars: &[char]) -> bool {
    chars.first().is_some_and(|c| c.is_uppercase())
}

fn capitalised_at(words: &str, upper: bool) -> String {
    let mut chars = words.chars();
    match (upper, chars.next()) {
        (true, Some(first)) => first.to_uppercase().chain(chars).collect(),
        _ => words.to_string(),
    }
}

pub fn said(sentence: &Sentence, body: &str) -> String {
    one_line(&collapse(&format!("{body}{}", sentence.ending)))
}

pub fn found_at(sentence: &Sentence, toks: &[Tok]) -> Option<usize> {
    the_one_run(&lex(&sentence.body), toks)
}

fn the_one_run(all: &[Tok], run: &[Tok]) -> Option<usize> {
    if run.is_empty() || run.len() > all.len() {
        return None;
    }
    let mut runs = (0..=all.len() - run.len()).filter(|&at| all[at..at + run.len()] == *run);
    match (runs.next(), runs.next()) {
        (Some(at), None) => Some(at),
        _ => None,
    }
}

pub fn put_in_the_run(sentence: &Sentence, run: &str, after: usize, words: &str) -> Vec<Candidate> {
    the_one_run(&lex(&sentence.body), &lex(run))
        .map(|at| {
            Candidate::of(Edit::Put {
                after: at + after,
                words: words.to_string(),
            })
        })
        .into_iter()
        .collect()
}

pub const MOST_FIX_STEPS: usize = 1_000_000;

#[derive(Debug, Default)]
pub struct Meter {
    taken: Cell<usize>,
}

impl Meter {
    pub fn take(&self, steps: usize) -> bool {
        match self.taken.get().checked_add(steps) {
            Some(total) if total <= MOST_FIX_STEPS => {
                self.taken.set(total);
                true
            }
            _ => {
                self.taken.set(MOST_FIX_STEPS);
                false
            }
        }
    }

    #[cfg(feature = "test-measures")]
    pub fn taken(&self) -> usize {
        self.taken.get()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unknown {
    pub from: usize,
    pub to: usize,
    pub written: String,
    pub known: Vec<String>,
}

impl Unknown {
    pub fn near(&self, meter: &Meter) -> Option<(String, Candidate)> {
        let name = format!("the {}", nearest(&self.written, &self.known, meter)?);
        let candidate = Candidate::of(Edit::Swap {
            from: self.from,
            to: self.to,
            words: name.clone(),
        });
        Some((name, candidate))
    }
}

fn distance(one: &[char], other: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=other.len()).collect();
    for (i, a) in one.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, b) in other.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if a == b {
                diagonal
            } else {
                1 + diagonal.min(above).min(row[j])
            };
            diagonal = above;
        }
    }
    row[other.len()]
}

fn nearest<'n>(written: &str, names: &'n [String], meter: &Meter) -> Option<&'n str> {
    let written: Vec<char> = written.chars().collect();
    let most = (written.len() / 3).max(1);
    let mut found: Vec<(usize, &str)> = Vec::new();
    for name in names {
        let chars: Vec<char> = name.chars().collect();
        if !meter.take((written.len() + 1) * (chars.len() + 1)) {
            return None;
        }
        let far = distance(&written, &chars);
        if far > 0 && far <= most && far < written.len() {
            found.push((far, name));
        }
    }
    found.sort();
    found.dedup_by(|one, other| one.1 == other.1);
    match found.as_slice() {
        [(far, name), rest @ ..] if rest.first().is_none_or(|next| next.0 > *far) => Some(name),
        _ => None,
    }
}
