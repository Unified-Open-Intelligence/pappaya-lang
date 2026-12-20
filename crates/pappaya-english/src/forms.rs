use crate::ir::{Arm, Case, Cond, Node, Pat, ProcRef, Stmt, Val, WrittenAt};
use crate::lex::Tok;
use crate::names::{lower_name, name_problem};
use crate::near_forms::{self, INCREASE, INCREASE_BY, SAID_AS_SAY};
use crate::reader::{Note, Reader, dedup, note_in};
use crate::scope::{Ctx, NameToks, name_tokens, word_key};
use pappaya_syntax::is_lower_name;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Sentence,
    Step,
    AfterComma,
    Case,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reading {
    Stmt(Stmt),
    Otherwise(Option<Stmt>),
    Case(Pat, Option<Stmt>),
    OtherwiseCase(Option<Stmt>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewName {
    pub key: String,
    pub strict: String,
}

impl NewName {
    pub fn bound(&self) -> crate::ir::Bound {
        crate::ir::Bound {
            strict: self.strict.clone(),
            quoted: self.key.starts_with('\''),
        }
    }
}

pub fn new_name(toks: &[Tok]) -> Option<NewName> {
    match name_tokens(toks)? {
        NameToks::Quoted(strict) => is_lower_name(&strict).then(|| NewName {
            key: format!("'{strict}'"),
            strict,
        }),
        NameToks::Words(words) => {
            if name_problem(&words).is_some() || toks.iter().skip(1).any(|t| t.is("the")) {
                return None;
            }
            Some(NewName {
                key: word_key(&words),
                strict: lower_name(&words),
            })
        }
    }
}

enum LoopNote {
    Absent,
    Counting,
    NothingRuns(Vec<String>),
}

fn loop_note(r: &Reader<'_, '_>, i: usize, j: usize) -> (usize, LoopNote) {
    if j > i
        && matches!(r.toks[j - 1], Tok::Close)
        && let Some(open) = r.group_start(j - 1)
    {
        match note_in(&r.toks[open + 1..j - 1]) {
            Some(Note::Counting) => return (open, LoopNote::Counting),
            Some(Note::NothingRuns(reason)) => {
                return (
                    open,
                    LoopNote::NothingRuns(reason.iter().map(Tok::spelled).collect()),
                );
            }
            _ => {}
        }
    }
    (j, LoopNote::Absent)
}

fn note_fits(
    note: &LoopNote,
    from: &Val,
    to: &Val,
    from_words: &[String],
    to_words: &[String],
) -> bool {
    let runs_backwards = matches!((from, to), (Val::Int(a), Val::Int(b)) if a > b);
    match note {
        LoopNote::Absent => true,
        LoopNote::Counting => !runs_backwards,
        LoopNote::NothingRuns(words) => {
            let said: Vec<String> = from_words
                .iter()
                .cloned()
                .chain(["is", "more", "than"].map(String::from))
                .chain(to_words.iter().cloned())
                .collect();
            runs_backwards && *words == said
        }
    }
}

pub struct Forms<'a, 'g> {
    pub r: Reader<'a, 'g>,
    pub sentence: usize,
    pub colon: bool,
    pub spot: Spot,
}

impl<'a, 'g> Forms<'a, 'g> {
    pub fn new(
        toks: &'a [Tok],
        ctx: &'a Ctx<'g>,
        sentence: usize,
        colon: bool,
        spot: Spot,
    ) -> Self {
        Forms::of(Reader::new(toks, ctx), sentence, colon, spot)
    }

    pub fn of(r: Reader<'a, 'g>, sentence: usize, colon: bool, spot: Spot) -> Self {
        Forms {
            r,
            sentence,
            colon,
            spot,
        }
    }

    fn n(&self) -> usize {
        self.r.toks.len()
    }

    pub fn too_many_readings(&self) -> bool {
        self.r.overflowed()
    }

    fn node(&self, stmt: Stmt) -> Node {
        Node {
            sentence: self.sentence,
            stmt,
        }
    }

    fn inline(&self, i: usize, ctx: &Ctx<'g>) -> Vec<Stmt> {
        let forms = Forms::of(
            self.r.within(i, self.n(), ctx),
            self.sentence,
            false,
            Spot::AfterComma,
        );
        forms
            .readings()
            .into_iter()
            .filter_map(|reading| match reading {
                Reading::Stmt(stmt) => Some(stmt),
                _ => None,
            })
            .collect()
    }

    fn body(&self, comma: Option<usize>, ctx: &Ctx<'g>) -> Vec<Option<Stmt>> {
        match comma {
            None => vec![None],
            Some(c) => self.inline(c + 1, ctx).into_iter().map(Some).collect(),
        }
    }

    fn splits(&self, i: usize) -> Vec<(usize, Option<usize>)> {
        let n = self.n();
        if self.colon {
            return vec![(n, None)];
        }
        (i..n)
            .filter(|&k| self.r.top(0, k) && matches!(self.r.toks[k], Tok::Comma))
            .map(|c| (c, Some(c)))
            .collect()
    }

    pub fn readings(&self) -> Vec<Reading> {
        let r = &self.r;
        if !r.balanced || self.n() == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        if self.spot == Spot::Case {
            out.extend(self.case());
        }
        if r.is(0, "otherwise") {
            out.extend(self.otherwise());
        }
        out.extend(self.statements().into_iter().map(Reading::Stmt));
        dedup(out)
    }

    fn otherwise(&self) -> Vec<Reading> {
        let n = self.n();
        let mut out = Vec::new();
        let case = self.spot == Spot::Case;
        let wrap = |s: Option<Stmt>| {
            if case {
                Reading::OtherwiseCase(s)
            } else {
                Reading::Otherwise(s)
            }
        };
        if n == 1 && self.colon {
            out.push(wrap(None));
        }
        if n > 2 && matches!(self.r.toks[1], Tok::Comma) && !self.colon {
            for stmt in self.inline(2, self.r.ctx) {
                let chained_if = matches!(stmt, Stmt::If { .. });
                if case && chained_if {
                    continue;
                }
                out.push(wrap(Some(stmt)));
            }
            if self.r.is(2, "if") {
                for stmt in self.if_chain_part(2) {
                    out.push(wrap(Some(stmt)));
                }
            }
        }
        if n > 2 && matches!(self.r.toks[1], Tok::Comma) && self.colon && self.r.is(2, "if") {
            for stmt in self.if_chain_part(2) {
                out.push(wrap(Some(stmt)));
            }
        }
        out
    }

    fn if_chain_part(&self, start: usize) -> Vec<Stmt> {
        let forms = Forms::of(
            self.r.within(start, self.n(), self.r.ctx),
            self.sentence,
            self.colon,
            Spot::Step,
        );
        forms.if_form(true)
    }

    fn case(&self) -> Vec<Reading> {
        let r = &self.r;
        let mut out = Vec::new();
        if !r.are(0, &["if", "it", "is"]) {
            return out;
        }
        for (end, comma) in self.splits(3) {
            for (pattern, binds) in self.pattern(3, end) {
                let mut ctx = r.ctx.clone();
                for bind in &binds {
                    ctx = ctx.with_local(bind.bound());
                }
                for body in self.body(comma, &ctx) {
                    out.push(Reading::Case(pattern.clone(), body));
                }
            }
        }
        out
    }

    pub fn case_binds(&self, end: usize) -> Option<Vec<NewName>> {
        self.pattern(3, end)
            .into_iter()
            .next()
            .map(|(_, binds)| binds)
    }

    fn pattern(&self, i: usize, j: usize) -> Vec<(Pat, Vec<NewName>)> {
        let r = &self.r;
        let mut out = Vec::new();
        if i >= j {
            return out;
        }
        for term in r.term(i, j) {
            let pat = match term {
                Val::Int(n) => Pat::Int(n),
                Val::Float(f) => Pat::Float(f),
                Val::Text(t) => Pat::Text(t),
                Val::Bool(b) => Pat::Bool(b),
                _ => continue,
            };
            out.push((pat, Vec::new()));
        }
        let bind = |a: usize, b: usize| -> Option<Option<NewName>> {
            if b == a + 1 && r.is(a, "anything") {
                return Some(None);
            }
            new_name(&r.toks[a..b]).map(Some)
        };
        let binds_of = |found: &[Option<NewName>]| -> Vec<NewName> {
            found.iter().flatten().cloned().collect()
        };
        if j == i + 2 && r.are(i, &["no", "value"]) {
            out.push((Pat::NoValue, Vec::new()));
        }
        let wrappers: [(&[&str], Wrap); 3] = [
            (&["some"], Pat::Some),
            (&["success", "with"], Pat::Success),
            (&["failure", "with"], Pat::Failure),
        ];
        for (words, make) in wrappers {
            if r.are(i, words)
                && let Some(b) = bind(i + words.len(), j)
            {
                let bound = b.as_ref().map(NewName::bound);
                out.push((make(bound), b.into_iter().collect()));
            }
        }
        if let Some(name) = name_tokens(&r.toks[i..j]) {
            for (kind, option) in r.option_named(&name, 0) {
                out.push((
                    Pat::Option {
                        kind,
                        option,
                        binds: Vec::new(),
                    },
                    Vec::new(),
                ));
            }
        }
        for k in r.tops(i, j, "with") {
            let Some(name) = name_tokens(&r.toks[i..k]) else {
                continue;
            };
            for arity in r.carried_counts(&name) {
                for (kind, option) in r.option_named(&name, arity) {
                    for ranges in r.series(k + 1, j, Some(arity), |a, b| bind(a, b).is_some()) {
                        let found: Option<Vec<Option<NewName>>> =
                            ranges.iter().map(|&(a, b)| bind(a, b)).collect();
                        let Some(found) = found else { continue };
                        out.push((
                            Pat::Option {
                                kind: kind.clone(),
                                option: option.clone(),
                                binds: found
                                    .iter()
                                    .map(|b| b.as_ref().map(NewName::bound))
                                    .collect(),
                            },
                            binds_of(&found),
                        ));
                    }
                }
            }
        }
        out
    }

    fn statements(&self) -> Vec<Stmt> {
        let exact = self.exact_statements();
        if exact.is_empty() {
            self.near_statements()
        } else {
            exact
        }
    }

    pub(crate) fn near_statements(&self) -> Vec<Stmt> {
        let r = &self.r;
        let n = self.n();
        let mut out = Vec::new();
        if self.colon || !near_forms::are_read() {
            return out;
        }
        if SAID_AS_SAY.iter().any(|word| r.is(0, word)) {
            for value in r.whole(1, n) {
                out.push(Stmt::Say {
                    value,
                    error: false,
                    no_end: false,
                });
            }
        }
        if r.is(0, INCREASE) {
            for k in r.tops(1, n, INCREASE_BY) {
                for place in self.place(1, k) {
                    for value in r.whole(k + 1, n) {
                        out.push(Stmt::Add {
                            value,
                            place: place.clone(),
                        });
                    }
                }
            }
        }
        out
    }

    pub(crate) fn exact_statements(&self) -> Vec<Stmt> {
        let r = &self.r;
        let first = match r.toks.first().and_then(Tok::word) {
            Some(word) => word.to_string(),
            None => return self.call(),
        };
        let mut out = match first.as_str() {
            "let" => self.binding("be", false),
            "start" => self.binding("at", true),
            "set" => self.set(),
            "add" => self.add(),
            "for" => {
                let mut found = self.for_each();
                found.extend(self.counting());
                found
            }
            "while" => self.while_form(),
            "if" => self.if_form(false),
            "depending" => self.depending(),
            "work" => self.work_out(),
            "stop" => self.alone(&["stop"], Stmt::Stop),
            "do" => self.alone(&["do", "nothing"], Stmt::DoNothing),
            "give" => self.give_back(),
            "say" => self.say(),
            "ask" => self.ask(),
            "read" => self.read(),
            "write" => self.write(),
            "rename" => self.rename(),
            _ => Vec::new(),
        };
        out.extend(self.call());
        out
    }

    fn alone(&self, words: &[&str], stmt: Stmt) -> Vec<Stmt> {
        if self.n() == words.len() && self.r.are(0, words) && !self.colon {
            vec![stmt]
        } else {
            Vec::new()
        }
    }

    fn named_with_kind(&self, i: usize, j: usize) -> Vec<(NewName, Option<crate::ir::KindIr>)> {
        let r = &self.r;
        let mut out = Vec::new();
        if let Some(name) = new_name(&r.toks[i..j]) {
            out.push((name, None));
        }
        if j > i + 2
            && matches!(r.toks[j - 1], Tok::Close)
            && let Some(open) = r.group_start(j - 1)
            && open > i
            && r.top(i, open)
            && let (Some(name), Some(kind)) = (new_name(&r.toks[i..open]), r.kind(open + 1, j - 1))
        {
            out.push((name, Some(kind)));
        }
        out
    }

    fn binding(&self, joiner: &str, mutable: bool) -> Vec<Stmt> {
        let r = &self.r;
        let n = self.n();
        let mut out = Vec::new();
        if self.colon {
            return out;
        }
        for k in r.tops(1, n, joiner) {
            for (name, kind) in self.named_with_kind(1, k) {
                for (text, fallback) in self.number_or(k + 1, n) {
                    out.push(Stmt::NumberOr {
                        mutable,
                        name: name.bound(),
                        kind: kind.clone(),
                        text,
                        fallback,
                    });
                }
                for value in r.whole(k + 1, n) {
                    out.push(Stmt::Let {
                        mutable,
                        name: name.bound(),
                        kind: kind.clone(),
                        value,
                    });
                }
            }
        }
        out
    }

    fn number_or(&self, i: usize, j: usize) -> Vec<(Val, Val)> {
        let r = &self.r;
        let mut out = Vec::new();
        if !r.are(i, &["the", "number", "written", "in"])
            || j < i + 9
            || !r.are(j - 4, &["if", "there", "is", "none"])
        {
            return out;
        }
        for c in i + 4..j - 4 {
            if r.top(i, c) && matches!(r.toks[c], Tok::Comma) && r.is(c + 1, "or") {
                for text in r.atom(i + 4, c) {
                    for fallback in r.atom(c + 2, j - 4) {
                        out.push((text.clone(), fallback));
                    }
                }
            }
        }
        out
    }

    pub fn place(&self, i: usize, j: usize) -> Vec<Val> {
        self.r.value(i, j).into_iter().filter(is_place).collect()
    }

    fn set(&self) -> Vec<Stmt> {
        let r = &self.r;
        let n = self.n();
        let mut out = Vec::new();
        if self.colon {
            return out;
        }
        for k in r.tops(1, n, "to") {
            for place in self.place(1, k) {
                for value in r.whole(k + 1, n) {
                    out.push(Stmt::Set {
                        place: place.clone(),
                        value,
                    });
                }
            }
        }
        out
    }

    fn add(&self) -> Vec<Stmt> {
        let r = &self.r;
        let n = self.n();
        let mut out = Vec::new();
        if self.colon {
            return out;
        }
        for k in r.tops(1, n, "to") {
            for place in self.place(k + 1, n) {
                for value in r.whole(1, k) {
                    out.push(Stmt::Add {
                        value,
                        place: place.clone(),
                    });
                }
            }
        }
        out
    }

    fn for_each(&self) -> Vec<Stmt> {
        let r = &self.r;
        let mut out = Vec::new();
        if !r.are(0, &["for", "each"]) {
            return out;
        }
        for k in r.tops(2, self.n(), "in") {
            let Some(item) = new_name(&r.toks[2..k]) else {
                continue;
            };
            for (end, comma) in self.splits(k + 1) {
                let lists = r.whole(k + 1, end);
                if lists.is_empty() {
                    continue;
                }
                let ctx = r.ctx.with_local(item.bound());
                for body in self.body(comma, &ctx) {
                    for list in &lists {
                        out.push(Stmt::ForEach {
                            item: item.bound(),
                            list: list.clone(),
                            body: body.iter().map(|s| self.node(s.clone())).collect(),
                        });
                    }
                }
            }
        }
        out
    }

    fn counting(&self) -> Vec<Stmt> {
        let r = &self.r;
        let mut out = Vec::new();
        if !r.are(0, &["for", "each"]) {
            return out;
        }
        for f in r.tops(2, self.n(), "from") {
            let Some(counter) = new_name(&r.toks[2..f]) else {
                continue;
            };
            for (end, comma) in self.splits(f + 1) {
                let (end, note) = loop_note(r, f + 1, end);
                for t in r.tops(f + 1, end, "to") {
                    let froms = r.value(f + 1, t);
                    let tos = r.value(t + 1, end);
                    if froms.is_empty() || tos.is_empty() {
                        continue;
                    }
                    let from_words = r.spelled(f + 1, t);
                    let to_words = r.spelled(t + 1, end);
                    let ctx = r.ctx.with_local(counter.bound());
                    for body in self.body(comma, &ctx) {
                        for from in &froms {
                            for to in tos
                                .iter()
                                .filter(|to| note_fits(&note, from, to, &from_words, &to_words))
                            {
                                out.push(Stmt::Count {
                                    counter: counter.bound(),
                                    from: from.clone(),
                                    to: to.clone(),
                                    body: body.iter().map(|s| self.node(s.clone())).collect(),
                                });
                            }
                        }
                    }
                }
            }
        }
        out
    }

    fn while_form(&self) -> Vec<Stmt> {
        let r = &self.r;
        let mut out = Vec::new();
        for (end, comma) in self.splits(1) {
            let conds = r.cond(1, end);
            if conds.is_empty() {
                continue;
            }
            for body in self.body(comma, r.ctx) {
                for cond in &conds {
                    out.push(Stmt::While {
                        cond: cond.clone(),
                        body: body.iter().map(|s| self.node(s.clone())).collect(),
                    });
                }
            }
        }
        out
    }

    pub fn if_form(&self, chained: bool) -> Vec<Stmt> {
        let r = &self.r;
        let mut out = Vec::new();
        if !r.is(0, "if") {
            return out;
        }
        for (end, comma) in self.splits(1) {
            let conds = r.cond(1, end);
            if conds.is_empty() {
                continue;
            }
            for body in self.body(comma, r.ctx) {
                for cond in &conds {
                    match (&body, chained) {
                        (
                            Some(Stmt::If {
                                arms,
                                otherwise: None,
                            }),
                            false,
                        ) if arms.len() == 1 => {
                            let inner = &arms[0];
                            out.push(Stmt::If {
                                arms: vec![Arm {
                                    sentence: self.sentence,
                                    cond: Cond::And(
                                        Box::new(cond.clone()),
                                        Box::new(inner.cond.clone()),
                                        WrittenAt::default(),
                                    ),
                                    body: inner.body.clone(),
                                }],
                                otherwise: None,
                            });
                            out.push(Stmt::If {
                                arms: vec![Arm {
                                    sentence: self.sentence,
                                    cond: cond.clone(),
                                    body: vec![self.node(body.clone().unwrap_or(Stmt::DoNothing))],
                                }],
                                otherwise: None,
                            });
                        }
                        _ => out.push(Stmt::If {
                            arms: vec![Arm {
                                sentence: self.sentence,
                                cond: cond.clone(),
                                body: body.iter().map(|s| self.node(s.clone())).collect(),
                            }],
                            otherwise: None,
                        }),
                    }
                }
            }
        }
        out
    }

    fn depending(&self) -> Vec<Stmt> {
        let r = &self.r;
        let mut out = Vec::new();
        if !r.are(0, &["depending", "on"]) {
            return out;
        }
        let n = self.n();
        if self.colon {
            for value in r.whole(2, n) {
                out.push(Stmt::Depending {
                    value,
                    cases: Vec::new(),
                });
            }
            return out;
        }
        let Some(colon) = (2..n).find(|&k| r.top(0, k) && matches!(r.toks[k], Tok::Colon)) else {
            return out;
        };
        let values = r.whole(2, colon);
        let parts = semicolon_parts(r, colon + 1, n);
        let mut cases_options: Vec<Vec<Case>> = vec![Vec::new()];
        for (a, b) in parts {
            let forms = Forms::of(r.within(a, b, r.ctx), self.sentence, false, Spot::Case);
            let mut next = Vec::new();
            for reading in forms.readings() {
                let case = match reading {
                    Reading::Case(pattern, body) => Case {
                        sentence: self.sentence,
                        pattern,
                        body: body.into_iter().map(|s| self.node(s)).collect(),
                    },
                    Reading::OtherwiseCase(body) => Case {
                        sentence: self.sentence,
                        pattern: Pat::Anything,
                        body: body.into_iter().map(|s| self.node(s)).collect(),
                    },
                    _ => continue,
                };
                for prefix in &cases_options {
                    let mut grown = prefix.clone();
                    grown.push(case.clone());
                    next.push(grown);
                }
            }
            cases_options = next;
        }
        for value in values {
            for cases in &cases_options {
                out.push(Stmt::Depending {
                    value: value.clone(),
                    cases: cases.clone(),
                });
            }
        }
        out
    }

    fn work_out(&self) -> Vec<Stmt> {
        let r = &self.r;
        if !r.are(0, &["work", "out"]) || self.colon {
            return Vec::new();
        }
        r.whole(2, self.n())
            .into_iter()
            .map(Stmt::WorkOut)
            .collect()
    }

    fn give_back(&self) -> Vec<Stmt> {
        let r = &self.r;
        let n = self.n();
        if !r.are(0, &["give", "back"]) || self.colon {
            return Vec::new();
        }
        let bracketed = r.group(2, n) && r.are(3, &["failure", "with"]);
        r.whole(2, n)
            .into_iter()
            .map(|value| Stmt::GiveBack {
                bracketed_failure: bracketed && matches!(value, Val::Failure(_)),
                value,
            })
            .collect()
    }

    fn say(&self) -> Vec<Stmt> {
        let r = &self.r;
        let n = self.n();
        let mut out = Vec::new();
        if !r.is(0, "say") || self.colon {
            return out;
        }
        for (end, error, no_end) in r.say_endings(1, n) {
            for value in r.whole(1, end) {
                out.push(Stmt::Say {
                    value,
                    error,
                    no_end,
                });
            }
        }
        out
    }

    fn ask(&self) -> Vec<Stmt> {
        let r = &self.r;
        let n = self.n();
        let mut out = Vec::new();
        if self.colon || !r.is(0, "ask") {
            return out;
        }
        if let Some(Tok::Text(prompt)) = r.toks.get(1)
            && r.are(2, &["and", "call", "the", "answer"])
            && let Some(name) = new_name(&r.toks[6..n])
        {
            out.push(Stmt::Ask {
                prompt: prompt.clone(),
                name: name.bound(),
            });
        }
        out
    }

    fn read(&self) -> Vec<Stmt> {
        let r = &self.r;
        let n = self.n();
        let mut out = Vec::new();
        if self.colon {
            return out;
        }
        let line = ["read", "a", "line", "and", "call", "it"];
        if r.are(0, &line)
            && let Some(name) = new_name(&r.toks[line.len()..n])
        {
            out.push(Stmt::ReadLine { name: name.bound() });
        }
        let rest = [
            "read", "the", "rest", "of", "the", "input", "and", "call", "it",
        ];
        if r.are(0, &rest)
            && let Some(name) = new_name(&r.toks[rest.len()..n])
        {
            out.push(Stmt::ReadRest { name: name.bound() });
        }
        if r.are(0, &["read", "the", "file"]) {
            for k in r.tops(3, n, "and") {
                if r.are(k, &["and", "call", "it"])
                    && let Some(name) = new_name(&r.toks[k + 3..n])
                {
                    for file in r.atom(3, k) {
                        out.push(Stmt::ReadFile {
                            file,
                            name: name.bound(),
                        });
                    }
                }
            }
        }
        out
    }

    fn write(&self) -> Vec<Stmt> {
        let r = &self.r;
        let n = self.n();
        let mut out = Vec::new();
        if self.colon || !r.is(0, "write") {
            return out;
        }
        for k in r.tops(1, n, "to") {
            if r.are(k, &["to", "the", "file"]) {
                for value in r.whole(1, k) {
                    for file in r.atom(k + 3, n) {
                        out.push(Stmt::WriteFile {
                            value: value.clone(),
                            file,
                        });
                    }
                }
            }
        }
        out
    }

    fn rename(&self) -> Vec<Stmt> {
        let r = &self.r;
        let n = self.n();
        let mut out = Vec::new();
        if self.colon || !r.are(0, &["rename", "the", "file"]) {
            return out;
        }
        for k in r.tops(3, n, "to") {
            for from in r.atom(3, k) {
                for to in r.atom(k + 1, n) {
                    out.push(Stmt::RenameFile {
                        from: from.clone(),
                        to,
                    });
                }
            }
        }
        out
    }

    fn call(&self) -> Vec<Stmt> {
        let r = &self.r;
        if self.colon {
            return Vec::new();
        }
        r.call(0, self.n(), true)
            .into_iter()
            .filter(|(proc, _)| !matches!(proc, ProcRef::Builtin(name) if matches!(*name, "print" | "write" | "read_line" | "read_all" | "read_file" | "write_file")))
            .map(|(proc, args)| Stmt::Call { proc, args })
            .collect()
    }
}

type Wrap = fn(Option<crate::ir::Bound>) -> Pat;

pub fn semicolon_parts(r: &Reader<'_, '_>, i: usize, j: usize) -> Vec<(usize, usize)> {
    let mut parts = Vec::new();
    let mut start = i;
    for k in i..j {
        if r.top(i, k) && matches!(r.toks[k], Tok::Semicolon) {
            parts.push((start, k));
            start = k + 1;
        }
    }
    parts.push((start, j));
    parts
}

pub fn is_place(value: &Val) -> bool {
    match value {
        Val::Local(_) | Val::Constant(_) | Val::Option { .. } => true,
        Val::Field(base, _) => is_place(base),
        Val::Item(base, _) => is_place(base),
        _ => false,
    }
}
