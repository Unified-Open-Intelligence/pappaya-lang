use std::fmt;

use pappaya_diag::Code;

use crate::explain::Explained;
use crate::fix::{Candidate, Unknown};
use crate::lex::{Tok, lex_bounds, lex_starts};
use crate::text::{Place, Sentence};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GCode {
    G0001,
    G0002,
    G0003,
    G0004,
    G0005,
    G0006,
    G0007,
    G0009,
    G0010,
    G0011,
}

impl GCode {
    pub const ALL: [GCode; 10] = [
        GCode::G0001,
        GCode::G0002,
        GCode::G0003,
        GCode::G0004,
        GCode::G0005,
        GCode::G0006,
        GCode::G0007,
        GCode::G0009,
        GCode::G0010,
        GCode::G0011,
    ];

    pub fn id(self) -> &'static str {
        match self {
            GCode::G0001 => "G0001",
            GCode::G0002 => "G0002",
            GCode::G0003 => "G0003",
            GCode::G0004 => "G0004",
            GCode::G0005 => "G0005",
            GCode::G0006 => "G0006",
            GCode::G0007 => "G0007",
            GCode::G0009 => "G0009",
            GCode::G0010 => "G0010",
            GCode::G0011 => "G0011",
        }
    }

    pub fn rule(self) -> &'static str {
        match self {
            GCode::G0001 | GCode::G0002 => "E11",
            GCode::G0003 | GCode::G0009 => "E5",
            GCode::G0004 | GCode::G0005 | GCode::G0006 => "E4",
            GCode::G0007 => "E3",
            GCode::G0010 | GCode::G0011 => "E15",
        }
    }

    pub fn meaning(self) -> &'static str {
        match self {
            GCode::G0001 => "no form fits the sentence",
            GCode::G0002 => "the sentence has two meanings",
            GCode::G0003 => "a term or word is not valid in its slot",
            GCode::G0004 => "a number or limit word inside a name or free words",
            GCode::G0005 => "unknown name",
            GCode::G0006 => "a name or definition given twice",
            GCode::G0007 => "a sentence out of place",
            GCode::G0009 => "a value of the wrong kind that the mapping would hide",
            GCode::G0010 => "more operators in one value than the reader reads",
            GCode::G0011 => "more reading steps for one sentence than the reader takes",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    English(GCode),
    Core(Code),
}

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Kind::English(code) => code.id(),
            Kind::Core(code) => code.id(),
        }
    }

    pub fn rule(self) -> &'static str {
        match self {
            Kind::English(code) => code.rule(),
            Kind::Core(code) => code.rule(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Where {
    Sentence(Place),
    Heading {
        title: String,
        file: String,
        line: u32,
    },
}

impl fmt::Display for Where {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Where::Sentence(place) => {
                match &place.chapter {
                    Some(title) => write!(f, "chapter {title}")?,
                    None => write!(f, "{}", place.file)?,
                }
                write!(
                    f,
                    ", sentence {} ({}:{}:{})",
                    place.number, place.file, place.line, place.col
                )
            }
            Where::Heading { title, file, line } => {
                write!(f, "heading of chapter {title} ({file}:{line}:1)")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenAt {
    pub file: String,
    pub line: u32,
    pub col: u32,
}

impl TokenAt {
    pub fn of(sentence: &Sentence, token: usize) -> Option<TokenAt> {
        let starts = lex_starts(&sentence.body).1;
        let (line, col) = *sentence.places.get(*starts.get(token)?)?;
        Some(TokenAt {
            file: sentence.place.file.clone(),
            line,
            col,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Blamed {
    pub line: u32,
    pub col: u32,
    pub end_line: u32,
    pub end_col: u32,
}

impl Blamed {
    pub(crate) fn tokens(sentence: &Sentence, from: usize, to: usize) -> Option<Blamed> {
        let (_, bounds) = lex_bounds(&sentence.body);
        let first = bounds.get(from)?.0;
        let last = bounds.get(to.checked_sub(1)?)?.1.checked_sub(1)?;
        let (line, col) = *sentence.places.get(first)?;
        let (end_line, last_col) = *sentence.places.get(last)?;
        Some(Blamed {
            line,
            col,
            end_line,
            end_col: last_col + 1,
        })
    }

    pub(crate) fn run(sentence: &Sentence, run: &[Tok]) -> Option<Blamed> {
        if run.is_empty() {
            return None;
        }
        let (all, _) = lex_bounds(&sentence.body);
        let from = all.windows(run.len()).position(|window| window == run)?;
        Blamed::tokens(sentence, from, from + run.len())
    }
}

#[derive(Debug, Clone)]
pub struct Refusal {
    pub kind: Kind,
    pub at: Where,
    pub sentence: String,
    pub message: String,
    pub shapes: Vec<&'static str>,
    pub readings: Vec<String>,
    pub token: Option<TokenAt>,
    pub blamed: Option<Blamed>,
    pub fix: Option<String>,
    pub(crate) candidates: Vec<Candidate>,
    pub(crate) unknown: Option<Unknown>,
    pub(crate) sentence_id: Option<usize>,
}

impl Refusal {
    pub fn new(code: GCode, at: Where, sentence: String, message: String) -> Refusal {
        Refusal {
            kind: Kind::English(code),
            at,
            sentence,
            message,
            shapes: Vec::new(),
            readings: Vec::new(),
            token: None,
            blamed: None,
            fix: None,
            candidates: Vec::new(),
            unknown: None,
            sentence_id: None,
        }
    }

    pub(crate) fn at_token(self, sentence: &Sentence, token: usize) -> Refusal {
        Refusal {
            token: TokenAt::of(sentence, token),
            blamed: Blamed::tokens(sentence, token, token + 1),
            ..self
        }
    }

    pub(crate) fn blaming(self, blamed: Option<Blamed>) -> Refusal {
        Refusal { blamed, ..self }
    }

    pub(crate) fn naming(self, unknown: Option<Unknown>) -> Refusal {
        Refusal { unknown, ..self }
    }

    pub(crate) fn fixed(&mut self, fix: String, asked: Option<&str>) {
        if let Some(name) = asked {
            self.message = format!("{}; did you mean `{name}`?", self.message);
        }
        self.fix = Some(fix);
    }

    pub(crate) fn trying(self, candidates: Vec<Candidate>) -> Refusal {
        Refusal { candidates, ..self }
    }

    pub fn at_sentence(code: GCode, sentence: &Sentence, message: impl Into<String>) -> Refusal {
        Refusal {
            sentence_id: Some(sentence.id),
            ..Refusal::new(
                code,
                Where::Sentence(sentence.place.clone()),
                sentence.shown.clone(),
                message.into(),
            )
        }
    }

    pub fn core(code: Code, sentence: &Sentence, explained: Explained) -> Refusal {
        Refusal {
            kind: Kind::Core(code),
            sentence_id: Some(sentence.id),
            ..Refusal::new(
                GCode::G0001,
                Where::Sentence(sentence.place.clone()),
                sentence.shown.clone(),
                explained.message,
            )
        }
    }

    pub fn core_at_start(code: Code, file: String, explained: Explained) -> Refusal {
        let place = Place {
            file,
            chapter: None,
            number: 0,
            line: 1,
            col: 1,
        };
        Refusal {
            kind: Kind::Core(code),
            ..Refusal::new(
                GCode::G0001,
                Where::Sentence(place),
                String::new(),
                explained.message,
            )
        }
    }

    pub fn heading(&self) -> String {
        format!(
            "{} ({}) at {}: {}",
            self.kind.id(),
            self.kind.rule(),
            self.at,
            one_line(&self.sentence)
        )
    }

    pub fn shown_heading(&self) -> String {
        match self.kind {
            Kind::English(_) => self.heading(),
            Kind::Core(_) => format!("E15 at {}: {}", self.at, one_line(&self.sentence)),
        }
    }

    pub fn code(&self) -> &'static str {
        self.kind.id()
    }

    pub fn rendered(&self, show: &dyn Fn(&str) -> String) -> String {
        let mut lines = vec![show(&self.shown_heading())];
        if !self.message.is_empty() {
            lines.push(format!("  {}", show(&self.message)));
        }
        for shape in &self.shapes {
            lines.push(format!("  = try: {}", show(shape)));
        }
        for reading in &self.readings {
            lines.push(format!("  = reading: {}", show(reading)));
        }
        if let Some(fix) = &self.fix {
            lines.push(format!("  = fix: {}", show(fix)));
        }
        lines.join("\n")
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.rendered(&|field| field.to_string()))
    }
}

pub(crate) fn one_line(sentence: &str) -> String {
    let mut out = String::new();
    let mut run = String::new();
    for c in sentence.chars().chain(['.']) {
        if c.is_whitespace() {
            run.push(c);
            continue;
        }
        if run.contains('\n') {
            out.push(' ');
        } else {
            out.push_str(&run);
        }
        run.clear();
        out.push(c);
    }
    out.pop();
    out
}
