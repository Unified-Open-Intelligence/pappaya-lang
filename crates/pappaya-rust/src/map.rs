use std::collections::BTreeMap;
use std::fmt::Write;
use std::num::NonZeroU32;

use pappaya_diag::Span;
use pappaya_english::{Origins, Place, Said};

pub const MAP_HEADER: &str = "pappaya source map 1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceMap {
    pub source: String,
    pub lines: Vec<(u32, Option<Span>)>,
    pub sentences: Option<BTreeMap<NonZeroU32, Said>>,
}

const UNMAPPED: &str = "-";
const SENTENCE: &str = " sentence ";
const STRICT: &str = "strict ";
const NO_CHAPTER: &str = "-";

impl SourceMap {
    pub fn origin(&self, rust_line: u32) -> Option<Span> {
        self.lines
            .iter()
            .rev()
            .find(|(line, _)| *line <= rust_line)
            .and_then(|(_, span)| *span)
    }

    pub fn said(&self, rust_line: u32) -> Option<&Said> {
        let sentence = self.origin(rust_line)?.sentence?;
        self.sentences.as_ref()?.get(&sentence)
    }

    pub(crate) fn name_sentences(&mut self, origins: &Origins, shown: fn(&str) -> String) {
        let said = origins.said();
        self.sentences = Some(
            self.lines
                .iter()
                .filter_map(|(_, span)| span.and_then(|span| span.sentence))
                .filter_map(|sentence| {
                    let found = said.get(usize::try_from(sentence.get() - 1).ok()?)?;
                    Some((sentence, shown_said(found, shown)))
                })
                .collect(),
        );
    }

    pub fn render(&self) -> String {
        let mut text = format!("{MAP_HEADER}\nsource {}\n", escaped(&self.source));
        for (line, span) in &self.lines {
            let said = span
                .and_then(|span| span.sentence)
                .and_then(|sentence| Some((sentence, self.sentences.as_ref()?.get(&sentence)?)));
            match (span, said) {
                (Some(span), Some((sentence, said))) => write!(
                    text,
                    "{line} {STRICT}{}{SENTENCE}{sentence} {}",
                    strict_place(span),
                    written_place(said)
                ),
                (Some(span), None) => {
                    write!(text, "{line} {}", strict_place(span)).and_then(|()| {
                        match span.sentence {
                            Some(sentence) => write!(text, "{SENTENCE}{sentence}"),
                            None => Ok(()),
                        }
                    })
                }
                (None, _) => write!(text, "{line} {UNMAPPED}"),
            }
            .expect("writing to a String");
            text.push('\n');
        }
        text
    }

    pub fn parse(text: &str) -> Option<SourceMap> {
        let mut lines = text.lines();
        if lines.next()? != MAP_HEADER {
            return None;
        }
        let source = unescaped(lines.next()?.strip_prefix("source ")?)?;
        let mut mapped = Vec::new();
        let mut sentences: Option<BTreeMap<NonZeroU32, Said>> = None;
        for entry in lines {
            let (line, rest) = entry.split_once(' ')?;
            let span = match rest.strip_prefix(STRICT) {
                Some(english) => {
                    let (span, sentence, said) = parse_english(english)?;
                    sentences.get_or_insert_default().insert(sentence, said);
                    Some(span)
                }
                None => parse_span(rest)?,
            };
            mapped.push((line.parse().ok()?, span));
        }
        Some(SourceMap {
            source,
            lines: mapped,
            sentences,
        })
    }
}

fn shown_said(said: &Said, shown: fn(&str) -> String) -> Said {
    Said {
        place: Place {
            file: shown(&said.place.file),
            chapter: said.place.chapter.as_deref().map(shown),
            ..said.place.clone()
        },
        sentence: shown(&said.sentence),
    }
}

fn strict_place(span: &Span) -> String {
    format!(
        "{}:{}-{}:{}",
        span.line, span.col, span.end_line, span.end_col
    )
}

fn written_place(said: &Said) -> String {
    let place = &said.place;
    let chapter = place
        .chapter
        .as_deref()
        .map_or_else(|| NO_CHAPTER.to_string(), quoted);
    format!(
        "file {} chapter {chapter} number {} line {} col {} says {}",
        quoted(&place.file),
        place.number,
        place.line,
        place.col,
        quoted(&said.sentence)
    )
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", escaped(text).replace('"', "\\\""))
}

struct Fields<'a> {
    rest: &'a str,
}

impl<'a> Fields<'a> {
    fn word(&mut self, expected: &str) -> Option<()> {
        self.rest = self.rest.strip_prefix(expected)?.strip_prefix(' ')?;
        Some(())
    }

    fn token(&mut self) -> Option<&'a str> {
        let (token, rest) = self.rest.split_once(' ').unwrap_or((self.rest, ""));
        self.rest = rest;
        Some(token)
    }

    fn number<T: std::str::FromStr>(&mut self, name: &str) -> Option<T> {
        self.word(name)?;
        self.token()?.parse().ok()
    }

    fn quoted(&mut self) -> Option<String> {
        let mut chars = self.rest.strip_prefix('"')?.char_indices();
        let mut text = String::new();
        while let Some((at, c)) = chars.next() {
            match c {
                '"' => {
                    let rest = &self.rest[at + 2..];
                    self.rest = rest.strip_prefix(' ').unwrap_or(rest);
                    return unescaped(&text);
                }
                '\\' => {
                    let (_, next) = chars.next()?;
                    if next != '"' {
                        text.push('\\');
                    }
                    text.push(next);
                }
                other => text.push(other),
            }
        }
        None
    }
}

fn parse_english(text: &str) -> Option<(Span, NonZeroU32, Said)> {
    let (place, rest) = text.split_once(SENTENCE)?;
    let Some(Some(span)) = parse_span(place) else {
        return None;
    };
    let mut fields = Fields { rest };
    let sentence: NonZeroU32 = fields.token()?.parse().ok()?;
    fields.word("file")?;
    let file = fields.quoted()?;
    fields.word("chapter")?;
    let chapter = match fields.rest.strip_prefix(NO_CHAPTER) {
        Some(rest) => {
            fields.rest = rest.strip_prefix(' ')?;
            None
        }
        None => Some(fields.quoted()?),
    };
    let number = fields.number("number")?;
    let line = fields.number("line")?;
    let col = fields.number("col")?;
    fields.word("says")?;
    let said = fields.quoted()?;
    if !fields.rest.is_empty() {
        return None;
    }
    Some((
        Span {
            sentence: Some(sentence),
            ..span
        },
        sentence,
        Said {
            place: Place {
                file,
                chapter,
                number,
                line,
                col,
            },
            sentence: said,
        },
    ))
}

fn parse_span(text: &str) -> Option<Option<Span>> {
    if text == UNMAPPED {
        return Some(None);
    }
    let (place, sentence) = match text.split_once(SENTENCE) {
        Some((place, sentence)) => (place, Some(sentence.parse::<NonZeroU32>().ok()?)),
        None => (text, None),
    };
    let (start, end) = place.split_once('-')?;
    let (start_line, start_col) = start.split_once(':')?;
    let (end_line, end_col) = end.split_once(':')?;
    Some(Some(Span {
        line: start_line.parse().ok()?,
        col: start_col.parse().ok()?,
        end_line: end_line.parse().ok()?,
        end_col: end_col.parse().ok()?,
        origin: 0,
        node: 0,
        sentence,
    }))
}

fn escaped(path: &str) -> String {
    let mut text = String::new();
    for c in path.chars() {
        match c {
            '\\' => text.push_str("\\\\"),
            '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"),
            other => text.push(other),
        }
    }
    text
}

fn unescaped(text: &str) -> Option<String> {
    let mut plain = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            plain.push(c);
            continue;
        }
        plain.push(match chars.next()? {
            '\\' => '\\',
            'n' => '\n',
            'r' => '\r',
            _ => return None,
        });
    }
    Some(plain)
}

pub(crate) struct Writer {
    text: String,
    line: u32,
    indent: usize,
    origin: Option<Span>,
    mapped: Vec<(u32, Option<Span>)>,
}

impl Writer {
    pub fn new() -> Writer {
        Writer {
            text: String::new(),
            line: 1,
            indent: 0,
            origin: None,
            mapped: Vec::new(),
        }
    }

    pub fn map_to(&mut self, origin: Option<Span>) {
        self.origin = origin;
    }

    pub fn line(&mut self, code: &str) {
        if code.is_empty() {
            self.text.push('\n');
            self.line += 1;
            return;
        }
        let recorded = self.mapped.last().and_then(|(_, last)| *last);
        if self.origin != recorded {
            self.mapped.push((self.line, self.origin));
        }
        for _ in 0..self.indent {
            self.text.push_str("    ");
        }
        self.text.push_str(code);
        self.text.push('\n');
        self.line += 1;
    }

    pub fn open(&mut self, code: &str) {
        self.line(code);
        self.indent += 1;
    }

    pub fn close(&mut self, code: &str) {
        self.indent -= 1;
        self.line(code);
    }

    pub fn reopen(&mut self, code: &str) {
        self.indent -= 1;
        self.line(code);
        self.indent += 1;
    }

    pub fn finish(self, source: &str) -> (String, SourceMap) {
        (
            self.text,
            SourceMap {
                source: source.to_string(),
                lines: self.mapped,
                sentences: None,
            },
        )
    }
}
