use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::rc::Rc;

use pappaya_diag::Code;
use pappaya_syntax::MAX_NESTING;

use crate::explain::Explained;
use crate::fix::Meter;
use crate::ir::{
    Cmp, Cond, Contradicted, KindIr, NoteAt, Op, ProcRef, Sides, Test, Val, WrittenAt,
};
use crate::lex::Tok;
use crate::names::number_words;
use crate::near_forms::{self, GREATER_THAN};
use crate::refusal::{GCode, Refusal};
use crate::scope::{Area, Ctx, NameToks, name_tokens, quoted_key};
use crate::text::Sentence;

pub const MOST_READINGS: usize = 64;
pub const MOST_OPERATORS: usize = 256;
pub const MOST_READING_STEPS: usize = 1_000_000;
const VALUE_LEVEL: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Overrun {
    Brackets { opening: usize, at: usize },
    Levels,
    Operators { at: usize, word: String },
    Steps,
}

impl Overrun {
    pub fn refusal(&self, sentence: &Sentence) -> Refusal {
        match self {
            Overrun::Brackets { opening, at } => nested(
                sentence,
                format!(
                    "this sentence has more than {MAX_NESTING} round brackets open at once: its {} \"(\" is the {} open",
                    ordinal(*opening),
                    ordinal(MAX_NESTING + 1)
                ),
            )
            .at_token(sentence, *at),
            Overrun::Levels => nested(
                sentence,
                format!("this nests more than {MAX_NESTING} levels deep"),
            ),
            Overrun::Operators { at, word } => Refusal::at_sentence(
                GCode::G0010,
                sentence,
                format!(
                    "this value has more than {MOST_OPERATORS} operators: reading stopped at its {}, \"{word}\"",
                    ordinal(MOST_OPERATORS + 1)
                ),
            )
            .at_token(sentence, *at),
            Overrun::Steps => Refusal::at_sentence(
                GCode::G0011,
                sentence,
                format!(
                    "reading this sentence takes more than {} steps",
                    grouped(MOST_READING_STEPS)
                ),
            ),
        }
    }
}

fn nested(sentence: &Sentence, message: String) -> Refusal {
    Refusal::core(Code::NestedTooDeeply, sentence, Explained { message })
}

pub fn too_deep(sentence: &Sentence, levels: &BTreeMap<usize, usize>, base: usize) -> Refusal {
    let crossing = levels
        .iter()
        .filter(|&(_, &depth)| base + depth > MAX_NESTING + 1)
        .min_by_key(|&(&at, &depth)| (depth, at));
    let Some((&at, _)) = crossing.filter(|_| base <= MAX_NESTING) else {
        return Overrun::Levels.refusal(sentence);
    };
    let toks = crate::lex::lex(&sentence.body);
    let mut word = toks[at].spelled();
    if matches!(&toks[at], Tok::Word(w) if w == "divided" || w == "followed") {
        word.push_str(" by");
    }
    nested(
        sentence,
        format!(
            "this nests more than {MAX_NESTING} levels deep: its {} \"{word}\" takes it to level {}",
            ordinal(levels.range(..=at).count()),
            MAX_NESTING + 1
        ),
    )
    .at_token(sentence, at)
}

fn ordinal(number: usize) -> String {
    let suffix = match (number % 10, number % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{number}{suffix}")
}

fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(feature = "test-measures")]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Measures {
    pub brackets: usize,
    pub operators: usize,
    pub steps: usize,
    pub replayed: usize,
}

#[derive(Debug, Default)]
pub struct Budget {
    steps: Cell<usize>,
    operators: RefCell<BTreeSet<usize>>,
    levels: RefCell<BTreeMap<usize, usize>>,
    deep: Cell<bool>,
    stop: RefCell<Option<Overrun>>,
    overflowed: Cell<bool>,
    replayed: Cell<usize>,
    meter: Option<Rc<Meter>>,
    #[cfg(feature = "test-measures")]
    brackets: Cell<usize>,
}

impl Budget {
    #[cfg(feature = "test-measures")]
    pub fn measures(&self) -> Measures {
        Measures {
            brackets: self.brackets.get(),
            operators: self.operators.borrow().len(),
            steps: self.steps.get(),
            replayed: self.replayed.get(),
        }
    }

    pub fn metered(meter: Rc<Meter>) -> Budget {
        Budget {
            meter: Some(meter),
            ..Budget::default()
        }
    }

    pub fn after_steps(steps: usize) -> Budget {
        Budget {
            steps: Cell::new(steps),
            ..Budget::default()
        }
    }

    pub fn steps(&self) -> usize {
        self.steps.get()
    }

    pub fn overflowed(&self) -> bool {
        self.overflowed.get()
    }

    pub fn replayed_in(&self, steps: usize) {
        self.replayed.set(steps);
    }

    pub fn overrun(&self) -> Option<Overrun> {
        let stop = self.stop.borrow().clone()?;
        Some(match stop {
            Overrun::Brackets { .. } => stop,
            _ if self.deep.get() => Overrun::Levels,
            _ => stop,
        })
    }

    pub fn levels(&self) -> BTreeMap<usize, usize> {
        self.levels.borrow().clone()
    }

    fn stopped(&self) -> bool {
        self.stop.borrow().is_some()
    }

    fn halt(&self, overrun: Overrun) {
        self.stop.borrow_mut().get_or_insert(overrun);
    }
}

fn val_levels(value: &Val) -> usize {
    match value {
        Val::Op(_, left, right, _) => 1 + val_levels(left).max(val_levels(right)),
        Val::Whether(cond) => cond_levels(cond),
        _ => 1,
    }
}

fn cond_levels(cond: &Cond) -> usize {
    match cond {
        Cond::Compare(_, left, right, _) => 1 + val_levels(left).max(val_levels(right)),
        Cond::Adjective(_, value) => 1 + val_levels(value),
        Cond::Test(_, values) => 1 + values.iter().map(val_levels).max().unwrap_or(0),
        Cond::Value(value) => val_levels(value),
        Cond::Not(inner) => 1 + cond_levels(inner),
        Cond::Lit(_) => 1,
        Cond::And(left, right, _) | Cond::Or(left, right, _) => {
            1 + cond_levels(left).max(cond_levels(right))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Cat {
    Whole,
    Followed,
    Sum,
    Product,
    AsText,
    Atom,
}

#[derive(Debug, Clone)]
struct Chain {
    items: Vec<Cond>,
    ands: Vec<bool>,
    joins: Vec<usize>,
    from: usize,
    to: usize,
}

type Wrapping = (&'static [&'static str], fn(Box<Val>) -> Val);

type Pieces = Vec<(usize, usize)>;

type SplitsFrom = HashMap<(usize, Option<usize>), Vec<Pieces>>;

const MEASURES: [Wrapping; 3] = [
    (&["the", "number", "of", "items", "in"], |v| {
        Val::ItemsIn(v, WrittenAt::default())
    }),
    (&["the", "number", "of", "characters", "in"], |v| {
        Val::CharactersIn(v, WrittenAt::default())
    }),
    (&["the", "negative", "of"], Val::Negative),
];
const NUMBER_WRITTEN: Wrapping = (&["the", "number", "written", "in"], Val::NumberWritten);
const SUCCESS_OF: Wrapping = (&["the", "success", "of"], Val::SuccessOf);
const CONTENTS: Wrapping = (&["the", "contents", "of", "the", "file"], Val::Contents);
const SOME: Wrapping = (&["some"], Val::Some);
const RESULTS_WITH: [Wrapping; 2] = [
    (&["success", "with"], |v| Val::Success(Some(v))),
    (&["failure", "with"], Val::Failure),
];

pub struct Reader<'a, 'g> {
    pub toks: &'a [Tok],
    depth: Vec<i32>,
    close: Vec<Option<usize>>,
    verbs: Vec<Vec<usize>>,
    words: Vec<usize>,
    pub balanced: bool,
    pub ctx: &'a Ctx<'g>,
    values: RefCell<HashMap<(Cat, usize, usize), Vec<Val>>>,
    chains: RefCell<HashMap<(usize, usize), Vec<Chain>>>,
    budget: Rc<Budget>,
    offset: usize,
    value: Cell<Option<(usize, usize)>>,
}

fn verbs_by_depth(toks: &[Tok], depth: &[i32]) -> Vec<Vec<usize>> {
    let mut verbs: Vec<Vec<usize>> = Vec::new();
    for (at, tok) in toks.iter().enumerate() {
        if !(tok.is("is") || tok.is("are")) {
            continue;
        }
        let Ok(level) = usize::try_from(depth[at]) else {
            continue;
        };
        if verbs.len() <= level {
            verbs.resize(level + 1, Vec::new());
        }
        verbs[level].push(at);
    }
    verbs
}

pub fn dedup<T: PartialEq>(items: Vec<T>) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    for item in items {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

impl<'a, 'g> Reader<'a, 'g> {
    fn cap<T>(&self, mut items: Vec<T>) -> Vec<T> {
        if items.len() > MOST_READINGS {
            self.budget.overflowed.set(true);
            items.truncate(MOST_READINGS);
        }
        items
    }

    pub fn overflowed(&self) -> bool {
        self.budget.overflowed()
    }

    pub fn budget(&self) -> Rc<Budget> {
        Rc::clone(&self.budget)
    }

    fn attempt(&self, i: usize) -> bool {
        self.inside_the_brackets(i) && self.step()
    }

    fn inside_the_brackets(&self, i: usize) -> bool {
        if self.depth[i] <= MAX_NESTING as i32 || self.budget.stopped() {
            return !self.budget.stopped();
        }
        let Some(at) = (0..i)
            .rev()
            .find(|&k| matches!(self.toks[k], Tok::Open) && self.depth[k] == MAX_NESTING as i32)
        else {
            return true;
        };
        let opening = self.toks[..=at]
            .iter()
            .filter(|tok| matches!(tok, Tok::Open))
            .count();
        self.budget.halt(Overrun::Brackets {
            opening,
            at: self.offset + at,
        });
        false
    }

    fn step(&self) -> bool {
        if self.budget.stopped() {
            return false;
        }
        let taken = self.budget.steps.get() + 1;
        self.budget.steps.set(taken);
        let metered = self.budget.meter.as_ref().is_none_or(|meter| meter.take(1));
        if taken > MOST_READING_STEPS || !metered {
            self.budget.halt(Overrun::Steps);
            return false;
        }
        true
    }

    fn reading<T>(&self, i: usize, j: usize, work: impl FnOnce() -> T) -> T {
        if self.value.get().is_some() {
            return work();
        }
        let stretch = (self.offset + i, self.offset + j);
        self.value.set(Some(stretch));
        self.over_the_operators(stretch);
        let found = work();
        self.value.set(None);
        found
    }

    fn over_the_operators(&self, (start, end): (usize, usize)) -> bool {
        let marked = self.budget.operators.borrow();
        let Some(&over) = marked.range(start..end).nth(MOST_OPERATORS) else {
            return false;
        };
        drop(marked);
        let word = self.operator_word(over - self.offset);
        self.budget.halt(Overrun::Operators { at: over, word });
        true
    }

    fn mark(&self, at: usize) -> Option<bool> {
        if self.budget.stopped() {
            return None;
        }
        let fresh = self.budget.operators.borrow_mut().insert(self.offset + at);
        let stretch = self
            .value
            .get()
            .unwrap_or((self.offset, self.offset + self.toks.len()));
        if self.over_the_operators(stretch) {
            return None;
        }
        Some(fresh)
    }

    fn unmark(&self, at: usize) {
        if !self.budget.stopped() {
            self.budget
                .operators
                .borrow_mut()
                .remove(&(self.offset + at));
        }
    }

    fn assembled(&self, at: usize, levels: usize) {
        let mut known = self.budget.levels.borrow_mut();
        let depth = known.entry(self.offset + at).or_insert(levels);
        *depth = (*depth).max(levels);
        if VALUE_LEVEL + levels > MAX_NESTING + 1 {
            self.budget.deep.set(true);
        }
    }

    fn sides(&self, left: (usize, usize), right: (usize, usize)) -> Sides {
        let at =
            |(from, to): (usize, usize)| WrittenAt(Some((self.offset + from, self.offset + to)));
        Sides {
            left: at(left),
            right: at(right),
        }
    }

    fn join(
        &self,
        op: Op,
        at: usize,
        sides: Sides,
        lefts: &[Val],
        rights: Vec<Val>,
        out: &mut Vec<Val>,
    ) {
        for right in rights {
            for left in lefts {
                let joined = Val::Op(op, Box::new(left.clone()), Box::new(right.clone()), sides);
                self.assembled(at, val_levels(&joined));
                out.push(joined);
            }
        }
    }

    fn operator_word(&self, at: usize) -> String {
        let mut word = self.toks[at].spelled();
        if self.is(at, "divided") || self.is(at, "followed") {
            word.push_str(" by");
        }
        word
    }

    pub fn new(toks: &'a [Tok], ctx: &'a Ctx<'g>) -> Reader<'a, 'g> {
        Reader::sharing(toks, ctx, Rc::default(), 0)
    }

    pub fn within<'b>(&self, start: usize, end: usize, ctx: &'b Ctx<'g>) -> Reader<'b, 'g>
    where
        'a: 'b,
    {
        Reader::sharing(
            &self.toks[start..end],
            ctx,
            self.budget(),
            self.offset + start,
        )
    }

    pub fn sharing(
        toks: &'a [Tok],
        ctx: &'a Ctx<'g>,
        budget: Rc<Budget>,
        offset: usize,
    ) -> Reader<'a, 'g> {
        let mut depth = Vec::with_capacity(toks.len() + 1);
        let mut close = vec![None; toks.len()];
        let mut words = Vec::new();
        let mut open = Vec::new();
        let mut level = 0;
        let mut balanced = true;
        for (index, tok) in toks.iter().enumerate() {
            depth.push(level);
            match tok {
                Tok::Word(_) => words.push(index),
                Tok::Open => {
                    open.push(index);
                    level += 1;
                    #[cfg(feature = "test-measures")]
                    budget.brackets.set(budget.brackets.get().max(open.len()));
                }
                Tok::Close => match open.pop() {
                    Some(start) => {
                        close[start] = Some(index);
                        level -= 1;
                    }
                    None => balanced = false,
                },
                _ => {}
            }
        }
        depth.push(level);
        balanced &= open.is_empty();
        let verbs = if balanced {
            verbs_by_depth(toks, &depth)
        } else {
            Vec::new()
        };
        Reader {
            toks,
            depth,
            close,
            verbs,
            words,
            balanced,
            ctx,
            values: RefCell::new(HashMap::new()),
            chains: RefCell::new(HashMap::new()),
            budget,
            offset,
            value: Cell::new(None),
        }
    }

    pub fn is(&self, k: usize, word: &str) -> bool {
        self.toks.get(k).is_some_and(|t| t.is(word))
    }

    pub fn are(&self, k: usize, words: &[&str]) -> bool {
        words.iter().enumerate().all(|(n, w)| self.is(k + n, w))
    }

    pub fn top(&self, i: usize, k: usize) -> bool {
        self.depth[k] == self.depth[i] && !matches!(self.toks[k], Tok::Close)
    }

    fn top_words(&self, anchor: usize, span: Range<usize>) -> impl Iterator<Item = usize> + '_ {
        let first = self.words.partition_point(|&k| k < span.start);
        self.words[first..]
            .iter()
            .copied()
            .take_while(move |&k| k < span.end)
            .filter(move |&k| self.top(anchor, k))
    }

    pub fn tops(&self, i: usize, j: usize, word: &str) -> Vec<usize> {
        self.top_words(i, i..j)
            .filter(|&k| self.is(k, word))
            .collect()
    }

    pub fn group(&self, i: usize, j: usize) -> bool {
        j > i + 1 && matches!(self.toks[i], Tok::Open) && self.close[i] == Some(j - 1)
    }

    pub fn group_start(&self, close_at: usize) -> Option<usize> {
        (0..close_at)
            .rev()
            .find(|&o| self.close[o] == Some(close_at))
    }

    pub fn spelled(&self, i: usize, j: usize) -> Vec<String> {
        self.toks[i..j].iter().map(Tok::spelled).collect()
    }

    fn verbs_in(&self, i: usize, j: usize) -> usize {
        let Some(verbs) = usize::try_from(self.depth[i])
            .ok()
            .and_then(|depth| self.verbs.get(depth))
        else {
            return 0;
        };
        verbs.partition_point(|&at| at < j) - verbs.partition_point(|&at| at < i)
    }

    fn memo(&self, cat: Cat, i: usize, j: usize, work: impl FnOnce() -> Vec<Val>) -> Vec<Val> {
        if !self.attempt(i) {
            return Vec::new();
        }
        if cat != Cat::Whole && i < j && self.verbs_in(i, j) > 0 {
            return Vec::new();
        }
        if let Some(found) = self.values.borrow().get(&(cat, i, j)) {
            return found.clone();
        }
        let found = if i >= j || !self.balanced {
            Vec::new()
        } else {
            self.reading(i, j, || self.cap(dedup(pappaya_syntax::deep(work))))
        };
        self.values.borrow_mut().insert((cat, i, j), found.clone());
        found
    }

    pub fn whole(&self, i: usize, j: usize) -> Vec<Val> {
        self.memo(Cat::Whole, i, j, || {
            let mut out = self.list(i, j);
            if self.is(i, "whether") {
                out.extend(
                    self.cond(i + 1, j)
                        .into_iter()
                        .map(|c| Val::Whether(Box::new(c))),
                );
            }
            out.extend(self.value(i, j));
            out
        })
    }

    pub fn value(&self, i: usize, j: usize) -> Vec<Val> {
        self.memo(Cat::Followed, i, j, || {
            let mut out = self.sum(i, j);
            for k in self.tops(i, j, "followed") {
                if k > i && self.is(k + 1, "by") && k + 2 < j {
                    let lefts = self.value(i, k);
                    if lefts.is_empty() {
                        continue;
                    }
                    if self.mark(k).is_none() {
                        return out;
                    }
                    let rights = self.sum(k + 2, j);
                    let sides = self.sides((i, k), (k + 2, j));
                    self.join(Op::Followed, k, sides, &lefts, rights, &mut out);
                }
            }
            out
        })
    }

    fn sum(&self, i: usize, j: usize) -> Vec<Val> {
        self.memo(Cat::Sum, i, j, || {
            let mut out = self.product(i, j);
            for k in self.top_words(i, i + 1..j.saturating_sub(1)) {
                let op = if self.is(k, "plus") {
                    Op::Plus
                } else if self.is(k, "minus") {
                    Op::Minus
                } else {
                    continue;
                };
                let lefts = self.sum(i, k);
                if lefts.is_empty() {
                    continue;
                }
                if self.mark(k).is_none() {
                    return out;
                }
                let rights = self.product(k + 1, j);
                let sides = self.sides((i, k), (k + 1, j));
                self.join(op, k, sides, &lefts, rights, &mut out);
            }
            out
        })
    }

    fn product(&self, i: usize, j: usize) -> Vec<Val> {
        self.memo(Cat::Product, i, j, || {
            let mut out = self.as_text(i, j);
            for k in self.top_words(i, i + 1..j.saturating_sub(1)) {
                let (op, width) = if self.is(k, "times") {
                    (Op::Times, 1)
                } else if self.are(k, &["divided", "by"]) {
                    (Op::Divided, 2)
                } else {
                    continue;
                };
                let lefts = self.product(i, k);
                if lefts.is_empty() {
                    continue;
                }
                if self.mark(k).is_none() {
                    return out;
                }
                let (op, end) = match (op, self.ending_note(k + width, j)) {
                    (Op::Divided, Some((open, Note::RemainderDropped))) => {
                        (Op::DividedDropping, open)
                    }
                    _ => (op, j),
                };
                let rights = self.as_text(k + width, end);
                let sides = self.sides((i, k), (k + width, end));
                self.join(op, k, sides, &lefts, rights, &mut out);
            }
            out
        })
    }

    fn as_text(&self, i: usize, j: usize) -> Vec<Val> {
        self.memo(Cat::AsText, i, j, || {
            let mut out = self.atom(i, j);
            if j >= i + 3 && self.are(j - 2, &["as", "text"]) {
                out.extend(
                    self.as_text(i, j - 2)
                        .into_iter()
                        .map(|v| Val::AsText(Box::new(v))),
                );
            }
            out
        })
    }

    pub fn atom(&self, i: usize, j: usize) -> Vec<Val> {
        self.memo(Cat::Atom, i, j, || {
            let mut out = Vec::new();
            if self.group(i, j) {
                out.extend(self.whole(i + 1, j - 1));
            }
            out.extend(self.term(i, j));
            out.extend(self.name_value(i, j));
            out.extend(self.phrase(i, j));
            out
        })
    }

    pub fn term(&self, i: usize, j: usize) -> Vec<Val> {
        let toks = &self.toks[i..j];
        let found = match toks {
            [Tok::Int(digits)] => digits.parse::<i64>().ok().map(Val::Int),
            [Tok::Decimal(digits)] => digits
                .parse::<f64>()
                .ok()
                .filter(|f| f.is_finite())
                .map(Val::Float),
            [Tok::Text(text)] => Some(Val::Text(text.clone())),
            [word] if word.is("true") => Some(Val::Bool(true)),
            [word] if word.is("false") => Some(Val::Bool(false)),
            [word] if word.is("nothing") => Some(Val::Nothing),
            _ => {
                let words: Option<Vec<&str>> = toks.iter().map(Tok::word).collect();
                words.and_then(|w| number_words(&w)).map(Val::Int)
            }
        };
        found.into_iter().collect()
    }

    fn name_value(&self, i: usize, j: usize) -> Vec<Val> {
        let toks = &self.toks[i..j];
        if self.ctx.area == Area::Adjective && toks.len() == 1 && toks[0].is("it") {
            return vec![Val::It];
        }
        if toks.len() == 2 && toks[0].is("the") && toks[1].is("arguments") {
            return vec![Val::Arguments];
        }
        let Some(name) = name_tokens(toks) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(local) = self.ctx.local(&name) {
            out.push(Val::Local(local.strict.clone()));
        }
        let globals = self.ctx.globals;
        let constant = match &name {
            NameToks::Quoted(strict) => globals.constants.values().find(|c| *c == strict).cloned(),
            NameToks::Words(_) => globals.constants.get(&name.key()).cloned(),
        };
        out.extend(constant.map(Val::Constant));
        out.extend(
            self.option_named(&name, 0)
                .into_iter()
                .map(|(kind, option)| Val::Option {
                    kind,
                    option,
                    args: Vec::new(),
                }),
        );
        out
    }

    pub fn carried_counts(&self, name: &NameToks) -> Vec<usize> {
        let globals = self.ctx.globals;
        let declared = match name {
            NameToks::Quoted(strict) => globals
                .quoted_options
                .get(&quoted_key(strict))
                .map(|o| o.arity),
            NameToks::Words(words) if io_option(words).is_some() => Some(1),
            NameToks::Words(_) => match globals.options.get(&name.key()) {
                Some(defs) if defs.len() == 1 => Some(defs[0].arity),
                _ => None,
            },
        };
        declared.filter(|&count| count > 0).into_iter().collect()
    }

    pub fn option_named(&self, name: &NameToks, arity: usize) -> Vec<(String, String)> {
        let globals = self.ctx.globals;
        match name {
            NameToks::Quoted(strict) => globals
                .quoted_options
                .get(&quoted_key(strict))
                .filter(|o| o.arity == arity)
                .map(|o| (o.kind.clone(), o.option.clone()))
                .into_iter()
                .collect(),
            NameToks::Words(words) => {
                if let Some(io) = io_option(words) {
                    return if arity == 1 {
                        vec![("IoError".to_string(), io.to_string())]
                    } else {
                        Vec::new()
                    };
                }
                match globals.options.get(&name.key()) {
                    Some(defs) if defs.len() == 1 && defs[0].arity == arity => {
                        vec![(defs[0].kind.clone(), defs[0].option.clone())]
                    }
                    _ => Vec::new(),
                }
            }
        }
    }

    pub fn series(
        &self,
        i: usize,
        j: usize,
        count: Option<usize>,
        fits: impl Fn(usize, usize) -> bool,
    ) -> Vec<Vec<(usize, usize)>> {
        let mut out = Vec::new();
        if count.is_none_or(|n| n == 1) && i < j && fits(i, j) {
            out.push(vec![(i, j)]);
        }
        if count != Some(1) {
            let mut known = HashMap::new();
            out.extend(self.series_from(i, j, count, &fits, &mut known));
        }
        out
    }

    fn series_from(
        &self,
        start: usize,
        j: usize,
        pieces: Option<usize>,
        fits: &impl Fn(usize, usize) -> bool,
        known: &mut SplitsFrom,
    ) -> Vec<Vec<(usize, usize)>> {
        if !self.attempt(start) {
            return Vec::new();
        }
        if let Some(found) = known.get(&(start, pieces)) {
            return found.clone();
        }
        let mut out = Vec::new();
        if pieces.is_none_or(|n| n >= 2) {
            for cut in start + 1..j.saturating_sub(1) {
                if !self.top(start, cut) || !fits(start, cut) {
                    continue;
                }
                if self.is(cut, "and") && pieces.is_none_or(|n| n == 2) && fits(cut + 1, j) {
                    out.push(vec![(start, cut), (cut + 1, j)]);
                }
                if matches!(self.toks[cut], Tok::Comma) {
                    let rest = pieces.map(|n| n - 1);
                    if rest.is_none_or(|n| n >= 2) {
                        for tail in self.series_from(cut + 1, j, rest, fits, known) {
                            let mut ranges = vec![(start, cut)];
                            ranges.extend(tail);
                            out.push(ranges);
                        }
                    }
                }
            }
        }
        known.insert((start, pieces), out.clone());
        out
    }

    fn slots(&self, ranges: &[(usize, usize)], whole: bool) -> Vec<Vec<Val>> {
        let mut out: Vec<Vec<Val>> = vec![Vec::new()];
        for &(a, b) in ranges {
            let choices = if whole {
                self.value(a, b)
            } else {
                self.atom(a, b)
            };
            let mut next = Vec::new();
            for prefix in &out {
                for choice in &choices {
                    let mut grown = prefix.clone();
                    grown.push(choice.clone());
                    next.push(grown);
                }
            }
            out = self.cap(next);
            if out.is_empty() {
                break;
            }
        }
        out
    }

    pub fn arguments(&self, i: usize, j: usize, arity: usize, whole: bool) -> Vec<Vec<Val>> {
        if arity == usize::MAX {
            let mut out = if i >= j { vec![Vec::new()] } else { Vec::new() };
            if i < j {
                out.extend(
                    self.series(i, j, Some(1), |_, _| true)
                        .iter()
                        .flat_map(|r| self.slots(r, whole)),
                );
            }
            return out;
        }
        if i >= j {
            return if arity == 0 {
                vec![Vec::new()]
            } else {
                Vec::new()
            };
        }
        if arity == 0 {
            return Vec::new();
        }
        let reads = |a: usize, b: usize| {
            if whole {
                !self.value(a, b).is_empty()
            } else {
                !self.atom(a, b).is_empty()
            }
        };
        self.series(i, j, Some(arity), reads)
            .iter()
            .flat_map(|ranges| self.slots(ranges, whole))
            .collect()
    }

    pub fn call(&self, i: usize, j: usize, whole: bool) -> Vec<(ProcRef, Vec<Val>)> {
        let mut out = Vec::new();
        let using = self.tops(i, j, "using");
        let mut splits: Vec<(usize, usize)> = using.iter().map(|&k| (k, k + 1)).collect();
        splits.push((j, j));
        for (name_end, args_start) in splits {
            if name_end <= i {
                continue;
            }
            if args_start == j && name_end != j {
                continue;
            }
            for (proc, arity) in self.ctx.globals.proc_named(&self.toks[i..name_end]) {
                for args in self.arguments(args_start, j, arity, whole) {
                    out.push((proc.clone(), args));
                }
            }
        }
        out
    }

    fn phrase(&self, i: usize, j: usize) -> Vec<Val> {
        let written = WrittenAt(Some((self.offset + i, self.offset + j)));
        let mut out: Vec<Val> = self
            .wrapping(i, j, &MEASURES)
            .into_iter()
            .map(|measure| match measure {
                Val::ItemsIn(inner, _) => Val::ItemsIn(inner, written),
                Val::CharactersIn(inner, _) => Val::CharactersIn(inner, written),
                other => other,
            })
            .collect();
        out.extend(self.remainder(i, j));
        out.extend(self.item_at(i, j));
        if self.are(i, &["the", "part", "of"]) {
            out.extend(self.part(i + 3, j));
        }
        out.extend(self.wrapping(i, j, &[NUMBER_WRITTEN]));
        out.extend(self.call_phrases(i, j));
        out.extend(self.wrapping(i, j, &[SUCCESS_OF]));
        out.extend(self.input_reads(i, j));
        out.extend(self.wrapping(i, j, &[CONTENTS]));
        if self.is(i, "the") {
            out.extend(self.field(i + 1, j));
        }
        if self.are(i, &["a", "new"]) {
            out.extend(self.new_record(i + 2, j));
        }
        out.extend(self.wrapping(i, j, &[SOME]));
        out.extend(self.bare_results(i, j));
        out.extend(self.wrapping(i, j, &RESULTS_WITH));
        out.extend(self.option_with(i, j));
        out
    }

    fn wrapping(&self, i: usize, j: usize, phrases: &[Wrapping]) -> Vec<Val> {
        phrases
            .iter()
            .filter(|(words, _)| self.are(i, words))
            .flat_map(|(words, wrap)| {
                self.atom(i + words.len(), j)
                    .into_iter()
                    .map(|v| wrap(Box::new(v)))
            })
            .collect()
    }

    fn remainder(&self, i: usize, j: usize) -> Vec<Val> {
        let mut out = Vec::new();
        if !self.are(i, &["the", "remainder", "of"]) {
            return out;
        }
        for k in self.tops(i + 3, j, "divided") {
            if self.is(k + 1, "by") {
                let lefts = self.atom(i + 3, k);
                if lefts.is_empty() {
                    continue;
                }
                if self.mark(k).is_none() {
                    return out;
                }
                let rights = self.atom(k + 2, j);
                let sides = self.sides((i + 3, k), (k + 2, j));
                self.join(Op::Remainder, k, sides, &lefts, rights, &mut out);
            }
        }
        out
    }

    fn item_at(&self, i: usize, j: usize) -> Vec<Val> {
        let mut out = Vec::new();
        if !self.are(i, &["the", "item", "at", "position"]) {
            return out;
        }
        let end = match self.ending_note(i + 4, j) {
            Some((open, Note::CountingFrom(from))) if counts_from_zero(from) => open,
            Some((_, Note::CountingFrom(_))) => return out,
            _ => j,
        };
        for k in self.tops(i + 4, end, "in") {
            for p in self.atom(i + 4, k) {
                for l in self.atom(k + 1, end) {
                    out.push(Val::Item(Box::new(l), Box::new(p.clone())));
                }
            }
        }
        out
    }

    fn call_phrases(&self, i: usize, j: usize) -> Vec<Val> {
        let mut out = Vec::new();
        if self.are(i, &["the", "result", "of"]) {
            match self.ending_note(i + 3, j) {
                Some((open, Note::Stopping)) => out.extend(
                    self.call(i + 3, open, false)
                        .into_iter()
                        .map(|(p, a)| Val::StoppingResultOf(p, a)),
                ),
                _ => {
                    let written = WrittenAt(Some((self.offset + i, self.offset + j)));
                    out.extend(
                        self.call(i + 3, j, false)
                            .into_iter()
                            .map(|(p, a)| Val::ResultOf(p, a, written)),
                    )
                }
            }
        }
        if self.are(i, &["the", "outcome", "of"]) {
            out.extend(
                self.call(i + 3, j, false)
                    .into_iter()
                    .map(|(p, a)| Val::OutcomeOf(p, a)),
            );
            if self.is(i + 3, "writing") {
                out.extend(self.outcome_of_writing(i + 4, j));
            }
            if self.are(i + 3, &["renaming", "the", "file"]) {
                out.extend(self.outcome_of_renaming(i + 6, j));
            }
            if self.is(i + 3, "saying") {
                out.extend(self.outcome_of_saying(i + 4, j));
            }
        }
        out
    }

    fn outcome_of_writing(&self, i: usize, j: usize) -> Vec<Val> {
        let mut out = Vec::new();
        for k in self.tops(i, j, "to") {
            if self.are(k + 1, &["the", "file"]) {
                for v in self.atom(i, k) {
                    for f in self.atom(k + 3, j) {
                        out.push(Val::OutcomeOfWriting(Box::new(v.clone()), Box::new(f)));
                    }
                }
            }
        }
        out
    }

    fn outcome_of_renaming(&self, i: usize, j: usize) -> Vec<Val> {
        let mut out = Vec::new();
        for k in self.tops(i, j, "to") {
            for from in self.atom(i, k) {
                for to in self.atom(k + 1, j) {
                    out.push(Val::OutcomeOfRenaming(Box::new(from.clone()), Box::new(to)));
                }
            }
        }
        out
    }

    fn outcome_of_saying(&self, i: usize, j: usize) -> Vec<Val> {
        self.say_endings(i, j)
            .into_iter()
            .flat_map(|(end, error, no_end)| {
                self.atom(i, end)
                    .into_iter()
                    .map(move |v| Val::OutcomeOfSaying {
                        value: Box::new(v),
                        error,
                        no_end,
                    })
            })
            .collect()
    }

    fn input_reads(&self, i: usize, j: usize) -> Vec<Val> {
        let whole = |words: &[&str]| j == i + words.len() && self.are(i, words);
        let mut out = Vec::new();
        if whole(&["the", "next", "line", "of", "the", "input"]) {
            out.push(Val::NextLine);
        }
        if whole(&["the", "rest", "of", "the", "input"]) {
            out.push(Val::RestOfInput);
        }
        out
    }

    fn bare_results(&self, i: usize, j: usize) -> Vec<Val> {
        let whole = |words: &[&str]| j == i + words.len() && self.are(i, words);
        let mut out = Vec::new();
        if whole(&["no", "value"]) {
            out.push(Val::NoValue);
        }
        if whole(&["success"]) {
            out.push(Val::Success(None));
        }
        out
    }

    pub fn say_endings(&self, i: usize, j: usize) -> Vec<(usize, bool, bool)> {
        let mut out = vec![(j, false, false)];
        let ends = |k: usize, words: &[&str]| k > i && k + words.len() == j && self.are(k, words);
        let error = ["on", "standard", "error"];
        let no_end = ["without", "a", "line", "end"];
        let both = ["on", "standard", "error", "without", "a", "line", "end"];
        if j >= 3 && ends(j - 3, &error) {
            out.push((j - 3, true, false));
        }
        if j >= 4 && ends(j - 4, &no_end) {
            out.push((j - 4, false, true));
        }
        if j >= 7 && ends(j - 7, &both) {
            out.push((j - 7, true, true));
        }
        out
    }

    fn part(&self, i: usize, j: usize) -> Vec<Val> {
        let mut out = Vec::new();
        if j == 0 || !matches!(self.toks[j - 1], Tok::Close) {
            return out;
        }
        let Some(open) = self.group_start(j - 1) else {
            return out;
        };
        if !self.top(i, open) {
            return out;
        }
        for f in self.tops(i, open, "from") {
            for k in self.tops(f + 1, open, "to") {
                if self.note(open, j, k + 1, open) != Some(false) {
                    continue;
                }
                for text in self.atom(i, f) {
                    for a in self.atom(f + 1, k) {
                        for b in self.atom(k + 1, open) {
                            out.push(Val::Part(
                                Box::new(text.clone()),
                                Box::new(a.clone()),
                                Box::new(b),
                            ));
                        }
                    }
                }
            }
        }
        out
    }

    pub fn note(&self, open: usize, j: usize, n_start: usize, n_end: usize) -> Option<bool> {
        let Note::Boundary { value, included } = note_in(&self.toks[open + 1..j - 1])? else {
            return None;
        };
        let written: Vec<String> = value.iter().map(Tok::spelled).collect();
        (written == self.spelled(n_start, n_end)).then_some(included)
    }

    fn field(&self, i: usize, j: usize) -> Vec<Val> {
        if !matches!(self.toks.get(i), Some(Tok::Word(_) | Tok::Quoted(_))) || self.is(i, "the") {
            return Vec::new();
        }
        let Some(k) = (i..j).find(|&k| self.top(i, k) && self.is(k, "of")) else {
            return Vec::new();
        };
        let Some(field) = self.field_named(&self.toks[i..k]) else {
            return Vec::new();
        };
        self.atom(k + 1, j)
            .into_iter()
            .map(|base| Val::Field(Box::new(base), field.clone()))
            .collect()
    }

    fn field_named(&self, toks: &[Tok]) -> Option<String> {
        let fields = &self.ctx.globals.fields;
        match name_tokens(toks)? {
            NameToks::Quoted(strict) => fields.values().find(|f| **f == strict).cloned(),
            NameToks::Words(words) if crate::names::name_problem(&words).is_none() => {
                fields.get(&NameToks::Words(words).key()).cloned()
            }
            NameToks::Words(_) => None,
        }
    }

    fn new_record(&self, i: usize, j: usize) -> Vec<Val> {
        let mut out = Vec::new();
        let globals = self.ctx.globals;
        if let Some(kind) = globals.kind_named(&self.toks[i..j])
            && globals.records.get(&kind).is_some_and(Vec::is_empty)
        {
            out.push(Val::New {
                kind,
                fields: Vec::new(),
            });
        }
        for k in self.tops(i, j, "with") {
            let Some(kind) = globals.kind_named(&self.toks[i..k]) else {
                continue;
            };
            let Some(field_names) = globals.records.get(&kind) else {
                continue;
            };
            let given = |a: usize, b: usize| self.field_values(a, b, field_names);
            for ranges in self.series(k + 1, j, None, |a, b| !given(a, b).is_empty()) {
                let mut partial: Vec<Vec<(String, Val)>> = vec![Vec::new()];
                for &(a, b) in &ranges {
                    let mut next = Vec::new();
                    for (field, value) in given(a, b) {
                        for prefix in &partial {
                            let mut grown = prefix.clone();
                            grown.push((field.clone(), value.clone()));
                            next.push(grown);
                        }
                    }
                    partial = self.cap(next);
                }
                out.extend(partial.into_iter().map(|fields| Val::New {
                    kind: kind.clone(),
                    fields,
                }));
            }
        }
        out
    }

    fn field_values(&self, a: usize, b: usize, field_names: &[String]) -> Vec<(String, Val)> {
        if self.is(a, "the") {
            return Vec::new();
        }
        let globals = self.ctx.globals;
        let mut out = Vec::new();
        for cut in a + 1..b {
            let Some(name) = name_tokens(&self.toks[a..cut]) else {
                continue;
            };
            let field = match &name {
                NameToks::Quoted(strict) => field_names.iter().find(|f| *f == strict),
                NameToks::Words(_) => globals
                    .fields
                    .get(&name.key())
                    .and_then(|f| field_names.iter().find(|g| *g == f)),
            };
            let Some(field) = field else { continue };
            out.extend(self.atom(cut, b).into_iter().map(|v| (field.clone(), v)));
        }
        out
    }

    fn option_with(&self, i: usize, j: usize) -> Vec<Val> {
        let mut out = Vec::new();
        for k in self.tops(i, j, "with") {
            let Some(name) = name_tokens(&self.toks[i..k]) else {
                continue;
            };
            if self.is(i, "the") {
                continue;
            }
            for arity in self.carried_counts(&name) {
                for (kind, option) in self.option_named(&name, arity) {
                    for args in self.arguments(k + 1, j, arity, false) {
                        out.push(Val::Option {
                            kind: kind.clone(),
                            option: option.clone(),
                            args,
                        });
                    }
                }
            }
        }
        out
    }

    pub fn list(&self, i: usize, j: usize) -> Vec<Val> {
        let mut out = Vec::new();
        if self.are(i, &["a", "list", "of"]) && i + 3 < j {
            out.extend(self.value(i + 3, j).into_iter().map(|v| Val::List(vec![v])));
            out.extend(self.items_from(i + 3, j).into_iter().map(Val::List));
        }
        if self.are(i, &["an", "empty", "list"]) {
            if j == i + 3 {
                out.push(Val::EmptyList(None));
            } else if self.is(i + 3, "of") {
                out.extend(self.plural(i + 4, j).map(|k| Val::EmptyList(Some(k))));
            }
        }
        out
    }

    fn items_from(&self, start: usize, j: usize) -> Vec<Vec<Val>> {
        let mut out = Vec::new();
        if !self.attempt(start) {
            return out;
        }
        for cut in start + 1..j.saturating_sub(1) {
            let is_and = self.is(cut, "and");
            if !self.top(start, cut) || !(is_and || matches!(self.toks[cut], Tok::Comma)) {
                continue;
            }
            let heads = self.value(start, cut);
            if heads.is_empty() {
                continue;
            }
            let tails: Vec<Vec<Val>> = if is_and {
                self.value(cut + 1, j)
                    .into_iter()
                    .map(|v| vec![v])
                    .collect()
            } else {
                self.items_from(cut + 1, j)
            };
            for head in &heads {
                for tail in &tails {
                    let mut items = vec![head.clone()];
                    items.extend(tail.iter().cloned());
                    out.push(items);
                }
            }
        }
        out
    }

    pub fn cond(&self, i: usize, j: usize) -> Vec<Cond> {
        let mut out = Vec::new();
        for chain in self.chain(i, j) {
            out.extend(fold(&chain, self.offset));
        }
        self.cap(dedup(out))
    }

    fn chain(&self, i: usize, j: usize) -> Vec<Chain> {
        if !self.attempt(i) {
            return Vec::new();
        }
        if let Some(found) = self.chains.borrow().get(&(i, j)) {
            return found.clone();
        }
        let found = if i >= j || !self.balanced {
            Vec::new()
        } else {
            self.reading(i, j, || {
                pappaya_syntax::deep(|| {
                    let mut out: Vec<Chain> = self
                        .atomic(i, j)
                        .into_iter()
                        .map(|c| Chain {
                            items: vec![c],
                            ands: Vec::new(),
                            joins: Vec::new(),
                            from: i,
                            to: j,
                        })
                        .collect();
                    for k in self.top_words(i, i + 1..j.saturating_sub(1)) {
                        let and = if self.is(k, "and") {
                            true
                        } else if self.is(k, "or") {
                            false
                        } else {
                            continue;
                        };
                        let lefts = self.chain(i, k);
                        if lefts.is_empty() {
                            continue;
                        }
                        let Some(fresh) = self.mark(k) else {
                            return self.cap(out);
                        };
                        let rights = self.atomic(k + 1, j);
                        if rights.is_empty() && fresh {
                            self.unmark(k);
                        }
                        for left in &lefts {
                            for right in &rights {
                                let mut grown = left.clone();
                                grown.items.push(right.clone());
                                grown.ands.push(and);
                                grown.joins.push(k);
                                grown.to = j;
                                let levels =
                                    fold(&grown, self.offset).iter().map(cond_levels).max();
                                self.assembled(k, levels.unwrap_or(0));
                                out.push(grown);
                            }
                        }
                    }
                    self.cap(out)
                })
            })
        };
        self.chains.borrow_mut().insert((i, j), found.clone());
        found
    }

    fn atomic(&self, i: usize, j: usize) -> Vec<Cond> {
        let mut out = Vec::new();
        if !self.attempt(i) {
            return out;
        }
        if i < j && self.verbs_in(i, j) > 1 {
            return out;
        }
        if self.group(i, j) {
            out.extend(self.cond(i + 1, j - 1));
        }
        if j >= i + 4 && self.are(j - 2, &["is", "false"]) && self.group(i, j - 2) {
            out.extend(
                self.cond(i + 1, j - 3)
                    .into_iter()
                    .map(|c| Cond::Not(Box::new(c))),
            );
        }
        if j == i + 1 && self.is(i, "true") {
            out.push(Cond::Lit(true));
        }
        if j == i + 1 && self.is(i, "false") {
            out.push(Cond::Lit(false));
        }
        for k in (i + 1..j).filter(|&k| self.top(i, k)) {
            if self.is(k, "is") || self.is(k, "are") {
                let subjects = self.value(i, k);
                if subjects.is_empty() {
                    continue;
                }
                for predicate in self.predicates(k + 1, j) {
                    for subject in &subjects {
                        out.push(predicate.apply(subject.clone()));
                    }
                }
            }
            let tests: [(&[&str], Test, bool); 4] = [
                (&["contains"], Test::Contains, false),
                (&["does", "not", "contain"], Test::Contains, true),
                (&["starts", "with"], Test::StartsWith, false),
                (&["does", "not", "start", "with"], Test::StartsWith, true),
            ];
            for (words, test, negated) in tests {
                if self.are(k, words) && k + words.len() < j {
                    for x in self.value(i, k) {
                        for y in self.value(k + words.len(), j) {
                            let found = Cond::Test(test, vec![x.clone(), y]);
                            out.push(if negated {
                                Cond::Not(Box::new(found))
                            } else {
                                found
                            });
                        }
                    }
                }
            }
        }
        out
    }

    fn predicates(&self, i: usize, j: usize) -> Vec<Predicate> {
        let mut out = Vec::new();
        if i >= j {
            return out;
        }
        let toks = &self.toks[i..j];
        if j == i + 1 && self.is(i, "true") {
            out.push(Predicate::Truth(true));
        }
        if j == i + 1 && self.is(i, "false") {
            out.push(Predicate::Truth(false));
        }
        if j == i + 2 && self.are(i, &["a", "digit"]) {
            out.push(Predicate::Digit(false));
        }
        if j == i + 3 && self.are(i, &["not", "a", "digit"]) {
            out.push(Predicate::Digit(true));
        }
        if let Some(adjective) = self.adjective(toks) {
            out.push(Predicate::Adjective(adjective, false));
        }
        if self.is(i, "not") {
            if let Some(adjective) = self.adjective(&toks[1..]) {
                out.push(Predicate::Adjective(adjective, true));
            }
            for v in self.value(i + 1, j) {
                out.push(Predicate::Compare(Cmp::Ne, v, NoteAt::default()));
            }
        }
        out.extend(self.comparisons(i, j));
        if out.is_empty() {
            out.extend(self.near_comparisons(i, j));
        }
        out
    }

    fn adjective(&self, toks: &[Tok]) -> Option<String> {
        let words: Vec<String> = toks
            .iter()
            .map(|t| t.word().map(str::to_string))
            .collect::<Option<_>>()?;
        self.ctx.globals.adjectives.get(&words.join(" ")).cloned()
    }

    fn near_comparisons(&self, i: usize, j: usize) -> Vec<Predicate> {
        if !near_forms::are_read() || !self.are(i, &GREATER_THAN) {
            return Vec::new();
        }
        let (end, note) = self.note_end(i, j);
        self.compared(i, j, note, vec![(Cmp::Gt, i + GREATER_THAN.len(), end)])
    }

    fn note_end(&self, i: usize, j: usize) -> (usize, Option<(usize, bool)>) {
        match self.trailing_note(i, j) {
            Some((open, included)) => (open, Some((open, included))),
            None => (j, None),
        }
    }

    fn comparisons(&self, i: usize, j: usize) -> Vec<Predicate> {
        let (end, note) = self.note_end(i, j);
        let prefixes: [(&[&str], Cmp); 10] = [
            (&["more", "than"], Cmp::Gt),
            (&["over"], Cmp::Gt),
            (&["less", "than"], Cmp::Lt),
            (&["fewer", "than"], Cmp::Lt),
            (&["under"], Cmp::Lt),
            (&["at", "least"], Cmp::Ge),
            (&["no", "less", "than"], Cmp::Ge),
            (&["no", "fewer", "than"], Cmp::Ge),
            (&["at", "most"], Cmp::Le),
            (&["no", "more", "than"], Cmp::Le),
        ];
        let mut shapes: Vec<(Cmp, usize, usize)> = Vec::new();
        for (words, cmp) in prefixes {
            if self.are(i, words) {
                shapes.push((cmp, i + words.len(), end));
            }
        }
        if self.are(i, &["up", "to"]) {
            shapes.push((Cmp::Le, i + 2, end));
        }
        let suffixes: [(&[&str], Cmp); 3] = [
            (&["or", "more"], Cmp::Ge),
            (&["or", "less"], Cmp::Le),
            (&["or", "fewer"], Cmp::Le),
        ];
        for (words, cmp) in suffixes {
            if end >= i + 3 && self.are(end - 2, words) {
                shapes.push((cmp, i, end - 2));
            }
        }
        if note.is_none() {
            if self.is(i, "exactly") {
                shapes.push((Cmp::Eq, i + 1, end));
            }
            let plain_truth = j == i + 1 && (self.is(i, "true") || self.is(i, "false"));
            if !plain_truth && !self.is(i, "not") {
                shapes.push((Cmp::Eq, i, end));
            }
        }
        self.compared(i, j, note, shapes)
    }

    fn compared(
        &self,
        i: usize,
        j: usize,
        note: Option<(usize, bool)>,
        shapes: Vec<(Cmp, usize, usize)>,
    ) -> Vec<Predicate> {
        let mut out = Vec::new();
        for (cmp, a, b) in shapes {
            if a >= b {
                continue;
            }
            let cmps = match note {
                None => vec![cmp],
                Some((open, _)) => match self.note(open, j, a, b) {
                    None => continue,
                    Some(included) => noted(cmp, included),
                },
            };
            let noted_at = if cmps.len() > 1 {
                NoteAt(Some(Contradicted {
                    words: (self.offset + i, self.offset + j),
                    bound: (self.offset + a, self.offset + b),
                }))
            } else {
                NoteAt::default()
            };
            for v in self.value(a, b) {
                for c in &cmps {
                    out.push(Predicate::Compare(*c, v.clone(), noted_at));
                }
            }
        }
        out
    }

    fn ending_note(&self, i: usize, j: usize) -> Option<(usize, Note<'a>)> {
        if j == 0 || !matches!(self.toks[j - 1], Tok::Close) {
            return None;
        }
        let open = self.group_start(j - 1)?;
        if open <= i || !self.top(i, open) {
            return None;
        }
        note_in(&self.toks[open + 1..j - 1]).map(|note| (open, note))
    }

    pub fn trailing_note(&self, i: usize, j: usize) -> Option<(usize, bool)> {
        if j == 0 || !matches!(self.toks[j - 1], Tok::Close) {
            return None;
        }
        let open = self.group_start(j - 1)?;
        if open <= i || !self.top(i, open) {
            return None;
        }
        match note_in(&self.toks[open + 1..j - 1]) {
            Some(Note::Boundary { value, included }) if !value.is_empty() => Some((open, included)),
            _ => None,
        }
    }

    pub fn kind(&self, i: usize, j: usize) -> Option<KindIr> {
        if i >= j {
            return None;
        }
        for k in (i + 1..j).filter(|&k| self.top(i, k)) {
            if self.are(k, &["or", "failure", "of"]) {
                let ok = self.kind_base(i, k)?;
                let err = self.kind(k + 3, j)?;
                return Some(KindIr::Result(Box::new(ok), Box::new(err)));
            }
        }
        self.kind_base(i, j)
    }

    fn kind_base(&self, i: usize, j: usize) -> Option<KindIr> {
        if i >= j {
            return None;
        }
        if self.group(i, j) {
            return self
                .kind(i + 1, j - 1)
                .filter(|k| matches!(k, KindIr::Result(..)));
        }
        let toks = &self.toks[i..j];
        let words: Vec<&str> = toks.iter().filter_map(Tok::word).collect();
        let all_words = words.len() == toks.len();
        if all_words {
            match words.as_slice() {
                ["number"] => return Some(KindIr::Number),
                ["decimal"] => return Some(KindIr::Decimal),
                ["text"] => return Some(KindIr::Text),
                ["true", "or", "false"] => return Some(KindIr::Bool),
                ["nothing"] => return Some(KindIr::Nothing),
                ["io", "error"] => return Some(KindIr::IoError),
                _ => {}
            }
        }
        if self.are(i, &["list", "of"]) {
            return self.plural(i + 2, j).map(|k| KindIr::List(Box::new(k)));
        }
        if self.is(i, "optional") {
            return self
                .kind_base(i + 1, j)
                .map(|k| KindIr::Optional(Box::new(k)));
        }
        self.ctx.globals.kind_named(toks).map(KindIr::Defined)
    }

    pub fn plural(&self, i: usize, j: usize) -> Option<KindIr> {
        if i >= j {
            return None;
        }
        if self.group(i, j) {
            return self
                .kind(i + 1, j - 1)
                .filter(|k| matches!(k, KindIr::Result(..)));
        }
        let toks = &self.toks[i..j];
        let words: Vec<&str> = toks.iter().filter_map(Tok::word).collect();
        if words.len() == toks.len() {
            match words.as_slice() {
                ["numbers"] => return Some(KindIr::Number),
                ["decimals"] => return Some(KindIr::Decimal),
                ["texts"] => return Some(KindIr::Text),
                ["true", "or", "false", "values"] => return Some(KindIr::Bool),
                ["nothing", "values"] => return Some(KindIr::Nothing),
                ["io", "errors"] => return Some(KindIr::IoError),
                _ => {}
            }
        }
        if self.are(i, &["lists", "of"]) {
            return self.plural(i + 2, j).map(|k| KindIr::List(Box::new(k)));
        }
        if self.is(i, "optional") {
            return self.plural(i + 1, j).map(|k| KindIr::Optional(Box::new(k)));
        }
        self.ctx
            .globals
            .kind_plural_named(toks)
            .map(KindIr::Defined)
    }
}

fn noted(cmp: Cmp, included: bool) -> Vec<Cmp> {
    match (cmp, included) {
        (Cmp::Gt, false) | (Cmp::Lt, false) | (Cmp::Ge, true) | (Cmp::Le, true) => vec![cmp],
        (Cmp::Gt, true) => vec![Cmp::Gt, Cmp::Ge],
        (Cmp::Lt, true) => vec![Cmp::Lt, Cmp::Le],
        (Cmp::Ge, false) => vec![Cmp::Ge, Cmp::Gt],
        (Cmp::Le, false) => vec![Cmp::Le, Cmp::Lt],
        _ => Vec::new(),
    }
}

#[derive(Debug, Clone)]
enum Predicate {
    Truth(bool),
    Digit(bool),
    Adjective(String, bool),
    Compare(Cmp, Val, NoteAt),
}

impl Predicate {
    fn apply(&self, subject: Val) -> Cond {
        let negate = |c: Cond, n: bool| if n { Cond::Not(Box::new(c)) } else { c };
        match self {
            Predicate::Truth(true) => Cond::Value(subject),
            Predicate::Truth(false) => Cond::Not(Box::new(Cond::Value(subject))),
            Predicate::Digit(negated) => negate(Cond::Test(Test::IsDigit, vec![subject]), *negated),
            Predicate::Adjective(name, negated) => {
                negate(Cond::Adjective(name.clone(), subject), *negated)
            }
            Predicate::Compare(cmp, value, noted_at) => {
                Cond::Compare(*cmp, subject, value.clone(), *noted_at)
            }
        }
    }
}

fn fold(chain: &Chain, offset: usize) -> Vec<Cond> {
    let n = chain.items.len();
    let start = |m: usize| {
        if m == 0 {
            chain.from
        } else {
            chain.joins[m - 1] + 1
        }
    };
    let end = |m: usize| {
        if m + 1 == n { chain.to } else { chain.joins[m] }
    };
    let join = |and: bool, a: Cond, b: Cond, from: usize, to: usize| {
        let written = WrittenAt(Some((offset + from, offset + to)));
        if and {
            Cond::And(Box::new(a), Box::new(b), written)
        } else {
            Cond::Or(Box::new(a), Box::new(b), written)
        }
    };
    let mut grouped_from_the_left = chain.items[0].clone();
    for m in 1..n {
        grouped_from_the_left = join(
            chain.ands[m - 1],
            grouped_from_the_left,
            chain.items[m].clone(),
            chain.from,
            end(m),
        );
    }
    let mut out = vec![grouped_from_the_left];
    let mixed = chain.ands.iter().any(|a| *a) && chain.ands.iter().any(|a| !*a);
    if mixed {
        let mut grouped_from_the_right = chain.items[n - 1].clone();
        for m in (0..n - 1).rev() {
            grouped_from_the_right = join(
                chain.ands[m],
                chain.items[m].clone(),
                grouped_from_the_right,
                start(m),
                chain.to,
            );
        }
        out.push(grouped_from_the_right);
    }
    out
}

fn io_option(words: &[String]) -> Option<&'static str> {
    match words {
        [w] if w == "missing" => Some("NotFound"),
        [w] if w == "denied" => Some("Denied"),
        [w] if w == "binary" => Some("NotText"),
        [w] if w == "failed" => Some("Failed"),
        _ => None,
    }
}

const COUNTING_NOTE: [&str; 7] = ["both", "ends", "included", "and", "worked", "out", "once"];
const NOTHING_RUNS: [&str; 3] = ["nothing", "runs", "because"];
const STOPPING_NOTE: [&str; 3] = ["stopping", "on", "failure"];
const REMAINDER_NOTE: [&str; 4] = ["the", "remainder", "is", "dropped"];
const COUNTING_FROM: [&str; 2] = ["counting", "from"];

pub enum Note<'t> {
    Boundary { value: &'t [Tok], included: bool },
    Counting,
    NothingRuns(&'t [Tok]),
    Stopping,
    RemainderDropped,
    CountingFrom(&'t [Tok]),
}

pub fn note_in(inner: &[Tok]) -> Option<Note<'_>> {
    if spelled_as(inner, &COUNTING_NOTE) {
        return Some(Note::Counting);
    }
    if spelled_as(inner, &STOPPING_NOTE) {
        return Some(Note::Stopping);
    }
    if spelled_as(inner, &REMAINDER_NOTE) {
        return Some(Note::RemainderDropped);
    }
    if inner.len() > COUNTING_FROM.len()
        && spelled_as(&inner[..COUNTING_FROM.len()], &COUNTING_FROM)
    {
        return Some(Note::CountingFrom(&inner[COUNTING_FROM.len()..]));
    }
    if inner.len() > NOTHING_RUNS.len() && spelled_as(&inner[..NOTHING_RUNS.len()], &NOTHING_RUNS) {
        return Some(Note::NothingRuns(&inner[NOTHING_RUNS.len()..]));
    }
    match inner {
        [value @ .., is, not, included]
            if is.is("is") && not.is("not") && included.is("included") =>
        {
            Some(Note::Boundary {
                value,
                included: false,
            })
        }
        [value @ .., is, included] if is.is("is") && included.is("included") => {
            Some(Note::Boundary {
                value,
                included: true,
            })
        }
        _ => None,
    }
}

fn counts_from_zero(from: &[Tok]) -> bool {
    match from {
        [Tok::Int(digits)] => digits.parse::<i64>() == Ok(0),
        _ => {
            let words: Option<Vec<&str>> = from.iter().map(Tok::word).collect();
            words.and_then(|w| number_words(&w)) == Some(0)
        }
    }
}

fn spelled_as(toks: &[Tok], words: &[&str]) -> bool {
    toks.len() == words.len() && toks.iter().zip(words).all(|(tok, word)| tok.is(word))
}

#[test]
fn word_positions_match_a_scan_at_each_bracket_depth() {
    use crate::lex::lex;
    use crate::scope::Globals;

    let ctx = Ctx {
        globals: &Globals::default(),
        locals: Vec::new(),
        area: Area::Main,
    };
    for input in [
        "",
        "1, 2, 3",
        r#"plus (1 plus (2 times 3)) plus "plus" 'plus' 4.5 and 5"#,
        ") plus (1 plus",
    ] {
        let tokens = lex(input);
        let reader = Reader::new(&tokens, &ctx);
        for i in 0..=tokens.len() {
            for j in 0..=tokens.len() {
                let scan = |k: &usize| reader.top(i, *k) && tokens[*k].word().is_some();
                assert!(reader.top_words(i, i..j).eq((i..j).filter(scan)));
                let inside = i + 1..j.saturating_sub(1);
                assert!(reader.top_words(i, inside.clone()).eq(inside.filter(scan)));
            }
        }
    }
}
