use crate::defs::{DefKind, def_kind};
use crate::lex::{Tok, lex};
use crate::names::plural_word;
use crate::refusal::{GCode, Kind, Refusal, Where};
use crate::text::Text;

pub const MOST_REFUSALS: usize = 50;
pub const READING_STOPPED: &str = "reading stopped after 50 refusals";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Stage {
    Text,
    Steps,
    Placed,
    Kinds,
    Shapes,
    Heads,
    Bodies,
    Statements,
    Values,
    Nesting,
    Core,
}

#[derive(Debug, Clone)]
pub struct Refused {
    pub refusals: Vec<Refusal>,
    pub stopped: bool,
    pub(crate) closed: Vec<bool>,
}

impl Refused {
    pub fn first(&self) -> &Refusal {
        self.refusals
            .first()
            .expect("a refused program has at least one refusal")
    }

    pub fn into_first(self) -> Box<Refusal> {
        Box::new(
            self.refusals
                .into_iter()
                .next()
                .expect("a refused program has at least one refusal"),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Made {
    Local,
    Constant,
    Adjective,
    Procedure,
    Kind,
    Part,
}

#[derive(Debug, Clone, Copy)]
struct Span {
    from: usize,
    to: usize,
    made: Made,
}

#[derive(Debug, Clone)]
struct Withheld {
    words: Vec<Tok>,
    maker: usize,
    known: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Uses {
    Unknown,
    Any,
}

type Order = ((usize, u32, u32), (u32, u32));

pub(crate) struct Tally {
    stage: Stage,
    files: Vec<String>,
    places: Vec<(String, u32, u32)>,
    toks: Vec<Vec<Tok>>,
    made: Vec<Vec<Span>>,
    owner: Vec<Option<usize>>,
    locals: Vec<Vec<usize>>,
    closed: Vec<Option<Stage>>,
    withheld: Vec<Withheld>,
    found: Vec<(Stage, Refusal)>,
    stopped: bool,
    mapped: usize,
}

impl Tally {
    pub(crate) fn new(text: &Text) -> Tally {
        let toks: Vec<Vec<Tok>> = text.sentences.iter().map(|s| lex(&s.body)).collect();
        let made = toks.iter().map(|t| made_names(t)).collect();
        let count = text.sentences.len();
        Tally {
            stage: Stage::Text,
            files: text.files.clone(),
            places: text
                .sentences
                .iter()
                .map(|s| (s.place.file.clone(), s.place.line, s.place.col))
                .collect(),
            toks,
            made,
            owner: vec![None; count],
            locals: vec![Vec::new(); count],
            closed: vec![None; count],
            withheld: Vec::new(),
            found: Vec::new(),
            stopped: false,
            mapped: 0,
        }
    }

    pub(crate) fn at(&mut self, stage: Stage) {
        self.settle();
        self.stage = stage;
    }

    pub(crate) fn full(&self) -> bool {
        self.stopped
    }

    pub(crate) fn refused(&self) -> bool {
        !self.found.is_empty()
    }

    pub(crate) fn mapped_one(&mut self) {
        self.mapped += 1;
    }

    #[cfg(feature = "test-measures")]
    pub(crate) fn mapped(&self) -> usize {
        self.mapped
    }

    pub(crate) fn latest_kept(&self) -> Option<usize> {
        self.found
            .iter()
            .filter(|(stage, _)| *stage == self.stage)
            .filter_map(|(_, refusal)| refusal.sentence_id)
            .max()
    }

    pub(crate) fn closed_count(&self) -> usize {
        self.closed.iter().filter(|closed| closed.is_some()).count()
    }

    pub(crate) fn closed(&self, id: usize) -> bool {
        self.closed.get(id).is_some_and(Option::is_some)
    }

    pub(crate) fn owns(&mut self, owner: usize, step: usize) {
        if let Some(slot) = self.owner.get_mut(step) {
            *slot = Some(owner);
        }
    }

    pub(crate) fn uses_locals(&mut self, id: usize, makers: Vec<usize>) {
        if let Some(slot) = self.locals.get_mut(id) {
            *slot = makers;
        }
    }

    pub(crate) fn local_made(&self, id: usize) -> Option<&[Tok]> {
        let toks = self.toks.get(id)?;
        self.made[id]
            .iter()
            .find(|span| span.made == Made::Local)
            .map(|span| &toks[span.from..span.to])
    }

    pub(crate) fn push(&mut self, refusal: Refusal) {
        self.take(refusal, Uses::Unknown);
    }

    pub(crate) fn push_all(&mut self, mut refusals: Vec<Refusal>) {
        refusals.sort_by_key(|refusal| self.order(refusal));
        for refusal in refusals {
            self.take(refusal, Uses::Any);
        }
    }

    pub(crate) fn uses_withheld(&self, id: usize) -> bool {
        self.uses(id, Uses::Any)
    }

    pub(crate) fn withhold(&mut self, id: usize) {
        if self.closed(id) {
            return;
        }
        self.closed[id] = Some(self.stage);
        self.hold_names(id);
    }

    pub(crate) fn withhold_users(&mut self) {
        let mut changed = true;
        while changed {
            changed = false;
            for id in 0..self.toks.len() {
                if !self.closed(id) && (self.uses_withheld(id) || self.owner_closed(id)) {
                    self.withhold(id);
                    changed = true;
                }
            }
        }
    }

    pub(crate) fn into_refused(mut self) -> Option<Refused> {
        self.settle();
        let first = (0..self.found.len())
            .min_by_key(|&index| (self.found[index].0, self.rank(&self.found[index].1)))?;
        let stopped = self.stopped;
        let closed = self.closed.iter().map(Option::is_some).collect();
        let keys: Vec<Order> = self.found.iter().map(|(_, r)| self.order(r)).collect();
        let mut others: Vec<(usize, Refusal)> = self
            .found
            .into_iter()
            .map(|(_, refusal)| refusal)
            .enumerate()
            .collect();
        let (_, chosen) = others.remove(first);
        others.sort_by_key(|(index, _)| keys[*index]);
        let refusals = std::iter::once(chosen)
            .chain(others.into_iter().map(|(_, refusal)| refusal))
            .collect();
        Some(Refused {
            refusals,
            stopped,
            closed,
        })
    }

    fn settle(&mut self) {
        if self.found.len() <= MOST_REFUSALS {
            return;
        }
        let stage = self.stage;
        let earlier = self.found.iter().filter(|(at, _)| *at != stage).count();
        let mut this: Vec<(Order, usize, (Stage, Refusal))> = Vec::new();
        let mut kept = Vec::with_capacity(self.found.len());
        for (index, entry) in std::mem::take(&mut self.found).into_iter().enumerate() {
            if entry.0 == stage {
                this.push((self.order(&entry.1), index, entry));
            } else {
                kept.push(entry);
            }
        }
        this.sort_by_key(|(order, index, _)| (*order, *index));
        this.truncate(MOST_REFUSALS.saturating_sub(earlier));
        this.sort_by_key(|(_, index, _)| *index);
        kept.extend(this.into_iter().map(|(_, _, entry)| entry));
        self.found = kept;
    }

    fn take(&mut self, refusal: Refusal, rule: Uses) {
        if self.full() && self.order(&refusal) >= self.latest() {
            return;
        }
        let id = refusal
            .sentence_id
            .or_else(|| self.sentence_at(&refusal.at));
        if let Some(id) = id {
            if self.closed[id].is_some_and(|stage| stage < self.stage) {
                return;
            }
            if self.uses(id, rule) || self.owner_closed(id) {
                self.withhold(id);
                return;
            }
        }
        let twice = refusal.kind == Kind::English(GCode::G0006);
        self.found.push((self.stage, refusal));
        if let Some(id) = id
            && !self.closed(id)
        {
            self.closed[id] = Some(self.stage);
            if !twice {
                self.hold_names(id);
            }
            if !self.stopped {
                self.drop_owned(id);
            }
        }
        self.stopped = self.stopped || self.found.len() >= MOST_REFUSALS;
    }

    fn drop_owned(&mut self, owner: usize) {
        let stage = self.stage;
        let owned: Vec<bool> = self
            .found
            .iter()
            .map(|(at, refusal)| {
                *at == stage
                    && refusal
                        .sentence_id
                        .is_some_and(|id| self.owned_by(id, owner))
            })
            .collect();
        let mut index = 0;
        self.found.retain(|_| {
            let keep = !owned[index];
            index += 1;
            keep
        });
    }

    fn owned_by(&self, id: usize, owner: usize) -> bool {
        let mut at = self.owner[id];
        while let Some(above) = at {
            if above == owner {
                return true;
            }
            at = self.owner[above];
        }
        false
    }

    fn latest(&self) -> Order {
        self.found
            .iter()
            .filter(|(stage, _)| *stage == self.stage)
            .map(|(_, refusal)| self.order(refusal))
            .max()
            .unwrap_or(((0, 0, 0), (0, 0)))
    }

    fn hold_names(&mut self, id: usize) {
        let toks = &self.toks[id];
        if def_kind(toks) == Some(DefKind::Program) {
            self.withheld.push(Withheld {
                words: vec![Tok::Word("give".to_string()), Tok::Word("back".to_string())],
                maker: id,
                known: false,
            });
        }
        for span in &self.made[id] {
            let known = match span.made {
                Made::Local => continue,
                Made::Adjective => self.stage >= Stage::Bodies,
                Made::Kind => self.stage >= Stage::Shapes,
                Made::Constant | Made::Procedure | Made::Part => false,
            };
            let words = toks[span.from..span.to].to_vec();
            if span.made == Made::Kind
                && let Some(Tok::Word(last)) = words.last()
            {
                let mut plural = words.clone();
                let at = plural.len() - 1;
                plural[at] = Tok::Word(plural_word(last));
                self.withheld.push(Withheld {
                    words: plural,
                    maker: id,
                    known,
                });
            }
            self.withheld.push(Withheld {
                words,
                maker: id,
                known,
            });
        }
    }

    fn uses(&self, id: usize, rule: Uses) -> bool {
        let Some(toks) = self.toks.get(id) else {
            return false;
        };
        let own = &self.made[id];
        let local = rule == Uses::Any
            && self.locals[id]
                .iter()
                .any(|&maker| maker != id && self.closed(maker));
        local
            || self.withheld.iter().any(|held| {
                held.maker != id
                    && (rule == Uses::Any || !held.known)
                    && mentions(toks, &held.words, own)
            })
    }

    pub(crate) fn owner_closed(&self, id: usize) -> bool {
        let mut at = self.owner[id];
        while let Some(owner) = at {
            if self.closed[owner].is_some_and(|stage| stage <= self.stage) {
                return true;
            }
            at = self.owner[owner];
        }
        false
    }

    fn sentence_at(&self, at: &Where) -> Option<usize> {
        let Where::Sentence(place) = at else {
            return None;
        };
        self.places.iter().position(|(file, line, col)| {
            *file == place.file && *line == place.line && *col == place.col
        })
    }

    fn rank(&self, refusal: &Refusal) -> (usize, u32, u32) {
        let file_rank = |file: &str| {
            self.files
                .iter()
                .position(|name| name == file)
                .unwrap_or(self.files.len())
        };
        match &refusal.at {
            Where::Sentence(place) => (file_rank(&place.file), place.line, place.col),
            Where::Heading { file, line, .. } => (file_rank(file), *line, 1),
        }
    }

    fn order(&self, refusal: &Refusal) -> Order {
        let rank = self.rank(refusal);
        let within = refusal
            .blamed
            .map_or((rank.1, rank.2), |blamed| (blamed.line, blamed.col));
        (rank, within)
    }
}

fn mentions(toks: &[Tok], words: &[Tok], own: &[Span]) -> bool {
    if words.is_empty() || words.len() > toks.len() {
        return false;
    }
    toks.windows(words.len()).enumerate().any(|(at, window)| {
        window == words
            && !own
                .iter()
                .any(|span| at < span.to && span.from < at + words.len())
    })
}

fn made_names(toks: &[Tok]) -> Vec<Span> {
    let Some(first) = toks.first().and_then(Tok::word) else {
        return Vec::new();
    };
    let end = toks.len();
    let mut spans = Vec::new();
    let mut name = |from: usize, to: usize, made: Made| {
        let to = (from..to)
            .find(|&at| matches!(toks[at], Tok::Open))
            .unwrap_or(to);
        let from = if to > from + 1 && toks[from].is("the") {
            from + 1
        } else {
            from
        };
        if from < to {
            spans.push(Span { from, to, made });
        }
    };
    match first {
        "let" => {
            if let Some(be) = top_word(toks, 1, &["be"]) {
                name(1, be, Made::Local);
            }
        }
        "start" => {
            if let Some(at) = top_word(toks, 1, &["at"]) {
                name(1, at, Made::Local);
            }
        }
        "read" | "ask" => {
            if let Some(call) = top_word(toks, 1, &["call"]) {
                let after = match (toks.get(call + 1), toks.get(call + 2)) {
                    (Some(it), _) if it.is("it") => call + 2,
                    (Some(the), Some(answer)) if the.is("the") && answer.is("answer") => call + 3,
                    _ => end,
                };
                name(after, end, Made::Local);
            }
        }
        "to" => {
            let stop = top_word(toks, 1, &["using", "giving"]);
            let comma = top_comma(toks, 1);
            let stop = stop.into_iter().chain(comma).min().unwrap_or(end);
            name(1, stop, Made::Procedure);
        }
        "the" => {
            if def_kind(toks) == Some(DefKind::Constant)
                && let Some(is) = top_word(toks, 1, &["is"])
            {
                name(1, is, Made::Constant);
            }
        }
        "each" => match def_kind(toks) {
            Some(DefKind::Record) => {
                if let Some(has) = top_word(toks, 1, &["has"]) {
                    name(1, has, Made::Kind);
                    for (from, to) in parts(toks, has + 1, &["and"]) {
                        name(from, to, Made::Part);
                    }
                }
            }
            Some(DefKind::Choice) => {
                if let Some(is) = top_word(toks, 1, &["is"]) {
                    name(1, is, Made::Kind);
                    for (from, to) in parts(toks, is + 3, &["or"]) {
                        name(from, to, Made::Part);
                    }
                }
            }
            Some(DefKind::Adjective) => {
                if let Some(is) = top_word(toks, 1, &["is"])
                    && let Some(when) = top_word(toks, is + 1, &["when"])
                {
                    name(is + 1, when, Made::Adjective);
                }
            }
            _ => {}
        },
        _ => {}
    }
    spans
}

fn depth_at(toks: &[Tok], at: usize) -> usize {
    let mut depth = 0usize;
    for tok in &toks[..at] {
        match tok {
            Tok::Open => depth += 1,
            Tok::Close => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth
}

fn top_comma(toks: &[Tok], from: usize) -> Option<usize> {
    let mut depth = depth_at(toks, from.min(toks.len()));
    for (at, tok) in toks.iter().enumerate().skip(from) {
        match tok {
            Tok::Open => depth += 1,
            Tok::Close => depth = depth.saturating_sub(1),
            Tok::Comma if depth == 0 => return Some(at),
            _ => {}
        }
    }
    None
}

fn top_word(toks: &[Tok], from: usize, words: &[&str]) -> Option<usize> {
    let mut depth = depth_at(toks, from.min(toks.len()));
    for (at, tok) in toks.iter().enumerate().skip(from) {
        match tok {
            Tok::Open => depth += 1,
            Tok::Close => depth = depth.saturating_sub(1),
            Tok::Word(word) if depth == 0 && words.contains(&word.as_str()) => return Some(at),
            _ => {}
        }
    }
    None
}

fn parts(toks: &[Tok], from: usize, last: &[&str]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut depth = 0usize;
    let mut start = from;
    let mut name_end: Option<usize> = None;
    for at in from..=toks.len() {
        let tok = toks.get(at);
        let ends = match tok {
            None => true,
            Some(Tok::Comma) | Some(Tok::Colon) => depth == 0,
            Some(Tok::Word(word)) => depth == 0 && last.contains(&word.as_str()),
            _ => false,
        };
        if ends {
            let to = name_end.unwrap_or(at);
            if start < to {
                found.push((start, to));
            }
            start = at + 1;
            name_end = None;
            continue;
        }
        match tok {
            Some(Tok::Open) => {
                if depth == 0 && name_end.is_none() {
                    name_end = Some(at);
                }
                depth += 1;
            }
            Some(Tok::Close) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    found
}
