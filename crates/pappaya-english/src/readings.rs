use std::collections::BTreeMap;
use std::rc::Rc;

use pappaya_diag::shown_as_it_is;

use crate::ir::{Cmp, Cond, NoteAt, Stmt, Val, WrittenAt};
use crate::lex::{Tok, lex, lex_bounds};
use crate::names::program_names_first;
use crate::program::for_each_body;
use crate::reader::Budget;
use crate::refusal::one_line;
use crate::text::{Sentence, collapse};
use crate::walk::{children, cond_children, stmt_parts};

#[derive(Default)]
struct Edits {
    opening: BTreeMap<usize, usize>,
    closing: BTreeMap<usize, usize>,
    phrases: BTreeMap<usize, Phrase>,
}

#[derive(Clone, Copy)]
struct Phrase {
    to: usize,
    cmp: Cmp,
    bound: (usize, usize),
}

struct Words<'w> {
    chars: &'w [char],
    bounds: &'w [(usize, usize)],
    edits: &'w Edits,
}

impl Edits {
    fn of(conds: &[&Cond], toks: &[Tok]) -> Option<Edits> {
        let mut edits = Edits::default();
        for cond in conds {
            let (left, right, and) = match cond {
                Cond::And(left, right, _) => (left, right, true),
                Cond::Or(left, right, _) => (left, right, false),
                Cond::Compare(cmp, _, _, NoteAt(Some(noted))) => {
                    phrase_words(*cmp)?;
                    let phrase = Phrase {
                        to: noted.words.1,
                        cmp: *cmp,
                        bound: noted.bound,
                    };
                    edits.phrases.insert(noted.words.0, phrase);
                    continue;
                }
                _ => continue,
            };
            if joined_by_and(left) == Some(!and) {
                edits.around(left, toks)?;
            }
            if joined_by_and(right).is_some() {
                edits.around(right, toks)?;
            }
        }
        Some(edits)
    }

    fn around(&mut self, cond: &Cond, toks: &[Tok]) -> Option<()> {
        let (Cond::And(_, _, WrittenAt(written)) | Cond::Or(_, _, WrittenAt(written))) = cond
        else {
            return None;
        };
        let (from, to) = (*written)?;
        if !in_written_brackets(toks, from, to) {
            *self.opening.entry(from).or_default() += 1;
            *self.closing.entry(to.checked_sub(1)?).or_default() += 1;
        }
        Some(())
    }

    fn opening_at(&self, token: usize) -> usize {
        self.opening.get(&token).copied().unwrap_or(0)
    }

    fn closing_at(&self, token: usize) -> usize {
        self.closing.get(&token).copied().unwrap_or(0)
    }
}

impl Words<'_> {
    fn put(&self, from: usize, to: usize) -> String {
        self.put_but(from, to, None)
    }

    fn put_but(&self, from: usize, to: usize, kept: Option<usize>) -> String {
        let mut out = String::new();
        let mut at = self.bounds.get(from).map_or(0, |(start, _)| *start);
        let mut token = from;
        while token < to {
            let (start, end) = self.bounds[token];
            let start = start.max(at);
            out.extend(&self.chars[at..start]);
            out.extend(std::iter::repeat_n('(', self.edits.opening_at(token)));
            let phrase = self
                .edits
                .phrases
                .get(&token)
                .filter(|_| kept != Some(token));
            if let Some(phrase) = phrase.copied() {
                out.push_str(&self.phrase(phrase));
                let (bound_from, bound_to) = phrase.bound;
                let outside = (token..phrase.to).filter(|t| !(bound_from..bound_to).contains(t));
                let closing: usize = outside.map(|t| self.edits.closing_at(t)).sum();
                out.extend(std::iter::repeat_n(')', closing));
                at = self.bounds[phrase.to - 1].1.max(start);
                token = phrase.to;
                continue;
            }
            let end = end.max(start);
            out.extend(&self.chars[start..end]);
            out.extend(std::iter::repeat_n(')', self.edits.closing_at(token)));
            at = end;
            token += 1;
        }
        out
    }

    fn phrase(&self, phrase: Phrase) -> String {
        let (words, included) = phrase_words(phrase.cmp).unwrap_or(("", true));
        let bound = self.put_but(phrase.bound.0, phrase.bound.1, Some(phrase.bound.0));
        let not = if included { "" } else { "not " };
        format!("{words} {bound} ({bound} is {not}included)")
    }
}

fn phrase_words(cmp: Cmp) -> Option<(&'static str, bool)> {
    match cmp {
        Cmp::Gt => Some(("more than", false)),
        Cmp::Lt => Some(("less than", false)),
        Cmp::Ge => Some(("at least", true)),
        Cmp::Le => Some(("at most", true)),
        Cmp::Eq | Cmp::Ne => None,
    }
}

fn joined_by_and(cond: &Cond) -> Option<bool> {
    match cond {
        Cond::And(..) => Some(true),
        Cond::Or(..) => Some(false),
        _ => None,
    }
}

fn in_written_brackets(toks: &[Tok], from: usize, to: usize) -> bool {
    let Some(open) = from.checked_sub(1) else {
        return false;
    };
    matches!(toks.get(open), Some(Tok::Open)) && closing_of(toks, open) == Some(to)
}

fn closing_of(toks: &[Tok], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (at, tok) in toks.iter().enumerate().skip(open) {
        match tok {
            Tok::Open => depth += 1,
            Tok::Close => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

pub fn every_cond<'c>(mut vals: Vec<&'c Val>, mut conds: Vec<&'c Cond>) -> Vec<&'c Cond> {
    let mut out = Vec::new();
    while !vals.is_empty() || !conds.is_empty() {
        if let Some(cond) = conds.pop() {
            out.push(cond);
            cond_children(cond, &mut vals, &mut conds);
        }
        if let Some(val) = vals.pop() {
            children(val, &mut vals, &mut conds);
        }
    }
    out
}

pub fn conds_in(stmt: &Stmt) -> Vec<&Cond> {
    let (vals, conds) = stmt_parts(stmt);
    let mut out = every_cond(vals, conds);
    for_each_body(stmt, &mut |body| {
        for node in body {
            out.extend(conds_in(&node.stmt));
        }
    });
    out
}

pub struct Stretch<'s> {
    pub sentence: &'s Sentence,
    pub toks: &'s [Tok],
    pub budget: &'s Budget,
}

impl Stretch<'_> {
    pub fn readings_said<T: PartialEq>(
        &self,
        readings: &[T],
        conds: impl Fn(&T) -> Vec<&Cond>,
        replay: impl Fn(&[Tok], Rc<Budget>) -> Vec<T>,
    ) -> Vec<String> {
        let (_, bounds) = lex_bounds(&self.sentence.body);
        let chars: Vec<char> = self.sentence.body.chars().collect();
        let mut steps = 0;
        let mut said = Vec::new();
        for reading in readings {
            let Some(edits) = Edits::of(&conds(reading), self.toks) else {
                break;
            };
            let words = Words {
                chars: &chars,
                bounds: &bounds,
                edits: &edits,
            };
            let body = words.put(0, self.toks.len());
            let budget = Rc::new(Budget::after_steps(steps));
            let again = program_names_first(
                || replay(&lex(&body), Rc::clone(&budget)),
                |found: &Vec<T>| !found.is_empty(),
            );
            steps = budget.steps();
            let line = one_line(&collapse(&format!(
                "{}{body}{}",
                self.sentence.prefix, self.sentence.ending
            )));
            let one_meaning = budget.overrun().is_none()
                && !budget.overflowed()
                && again.len() == 1
                && again[0] == *reading;
            if !one_meaning || !line.chars().all(shown_as_it_is) {
                break;
            }
            said.push(line);
        }
        self.budget.replayed_in(steps);
        if said.len() == readings.len() {
            said
        } else {
            Vec::new()
        }
    }
}
