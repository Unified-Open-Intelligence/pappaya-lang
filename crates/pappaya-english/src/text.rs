use crate::case_folding::fold;
use crate::legacy::worded_as_before;
use crate::lex::{CLOSING_CURLY, OPENING_CURLY};
use crate::refusal::{GCode, Refusal, Where};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

#[derive(Debug, Clone)]
pub struct SourceFile {
    pub name: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub file: String,
    pub chapter: Option<String>,
    pub number: usize,
    pub line: u32,
    pub col: u32,
}

#[derive(Debug, Clone)]
pub struct Sentence {
    pub id: usize,
    pub file_index: usize,
    pub place: Place,
    pub shown: String,
    pub prefix: String,
    pub body: String,
    pub ending: &'static str,
    pub places: Vec<(u32, u32)>,
    pub step: Option<Vec<u32>>,
    pub colon: bool,
    pub end: (u32, u32),
}

impl Sentence {
    pub fn rewritten(&mut self, body: String) {
        let start = self.places.first().copied().unwrap_or((self.place.line, 1));
        self.places = vec![start; body.chars().count()];
        self.shown = collapse(&format!("{}{}{}", self.prefix, body, self.ending));
        self.body = body;
    }
}

#[derive(Debug, Clone)]
pub struct Chapter {
    pub file_index: usize,
    pub title: Option<String>,
    pub sentences: Vec<usize>,
}

#[derive(Debug, Default)]
pub struct Text {
    pub files: Vec<String>,
    pub sentences: Vec<Sentence>,
    pub chapters: Vec<Chapter>,
}

struct Line<'a> {
    number: u32,
    text: &'a str,
}

enum LineKind {
    Blank,
    Heading(String),
    Numbered(Vec<u32>, usize),
    Plain,
}

fn is_space(c: char) -> bool {
    c.is_whitespace() && c != '\n'
}

fn classify(text: &str) -> LineKind {
    if text.trim().is_empty() {
        return LineKind::Blank;
    }
    if let Some(title) = heading_title(text) {
        return LineKind::Heading(title);
    }
    match step_number(text) {
        Some((number, end)) => LineKind::Numbered(number, end),
        None => LineKind::Plain,
    }
}

fn heading_title(text: &str) -> Option<String> {
    let title: String = text.strip_prefix("# ")?.nfc().collect();
    let words: Vec<&str> = title.split(' ').collect();
    let good_word = |word: &str| {
        let mut chars = word.chars();
        chars.next().is_some_and(char::is_alphanumeric)
            && chars.all(|c| c.is_alphanumeric() || is_combining_mark(c))
    };
    let starts_with_letter = title.chars().next().is_some_and(char::is_alphabetic);
    (starts_with_letter && words.iter().all(|word| good_word(word))).then_some(title)
}

pub fn step_number(text: &str) -> Option<(Vec<u32>, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let mut i = chars.iter().take_while(|c| is_space(**c)).count();
    let mut numbers = Vec::new();
    loop {
        let start = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        if i == start || chars.get(i) != Some(&'.') {
            break;
        }
        let digits: String = chars[start..i].iter().collect();
        numbers.push(digits.parse::<u32>().unwrap_or(u32::MAX));
        i += 1;
        if chars.get(i).is_some_and(|c| is_space(*c)) {
            return Some((numbers, i + 1));
        }
    }
    None
}

struct Pending {
    line: u32,
    col: u32,
    step: Option<Vec<u32>>,
    prefix: String,
    body: String,
    places: Vec<(u32, u32)>,
    last: (u32, u32),
}

struct Splitter<'a> {
    file_index: usize,
    file: &'a str,
    text: Text,
    chapter: usize,
    numbers: Vec<usize>,
    pending: Option<Pending>,
    refusals: Vec<Refusal>,
    titles: Vec<String>,
    open_text: bool,
}

impl<'a> Splitter<'a> {
    fn chapter_title(&self) -> Option<String> {
        self.text.chapters[self.chapter].title.clone()
    }

    fn finish(&mut self, colon: bool, end: &'static str, ending_at: Option<(u32, u32)>) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        let (last_line, last_col) = ending_at.unwrap_or(pending.last);
        let lead = pending
            .body
            .chars()
            .take_while(|c| c.is_whitespace())
            .count();
        let body = pending.body.trim().to_string();
        let places = pending.places[lead..lead + body.chars().count()].to_vec();
        if body.is_empty() && pending.step.is_none() {
            return;
        }
        let chapter = self.chapter;
        self.numbers[chapter] += 1;
        let id = self.text.sentences.len();
        let shown = collapse(&format!("{}{}{}", pending.prefix, body, end));
        self.text.sentences.push(Sentence {
            id,
            file_index: self.file_index,
            place: Place {
                file: self.file.to_string(),
                chapter: self.chapter_title(),
                number: self.numbers[chapter],
                line: pending.line,
                col: pending.col,
            },
            shown,
            prefix: pending.prefix,
            body,
            ending: end,
            places,
            step: pending.step,
            colon,
            end: (last_line, last_col + 1),
        });
        self.text.chapters[chapter].sentences.push(id);
    }

    fn start(&mut self, line: u32, col: u32, step: Option<Vec<u32>>, prefix: String) {
        let written = prefix.trim_end().chars().count() as u32;
        self.pending = Some(Pending {
            line,
            col,
            step,
            prefix,
            body: String::new(),
            places: Vec::new(),
            last: (line, col + written - 1),
        });
    }

    fn push_char(&mut self, line: u32, col: u32, c: char) {
        if self.pending.is_none() {
            if is_space(c) {
                return;
            }
            self.start(line, col, None, String::new());
        }
        if let Some(pending) = &mut self.pending {
            pending.body.push(c);
            pending.places.push((line, col));
            if !c.is_whitespace() {
                pending.last = (line, col);
            }
        }
    }

    fn heading(&mut self, line: u32, title: String, written: &str) {
        self.finish(false, "", None);
        if let Some(earlier) = self.titles.iter().find(|t| same_title(t, &title)) {
            let message = if *earlier == title {
                format!("two chapters are titled {title}")
            } else {
                format!(
                    "two chapters are titled {earlier} and {title}, and letter case does not count in a title"
                )
            };
            self.refusals.push(Refusal::new(
                GCode::G0006,
                Where::Heading {
                    title: title.clone(),
                    file: self.file.to_string(),
                    line,
                },
                written.to_string(),
                message,
            ));
        }
        self.titles.push(title.clone());
        self.text.chapters.push(Chapter {
            file_index: self.file_index,
            title: Some(title),
            sentences: Vec::new(),
        });
        self.numbers.push(0);
        self.chapter = self.text.chapters.len() - 1;
    }

    fn scan(&mut self, line: &Line<'_>, from: usize) {
        let chars: Vec<char> = line.text.chars().collect();
        let mut i = from;
        let mut quote: Option<char> = self.open_text.then_some('"');
        while i < chars.len() {
            let c = chars[i];
            let col = i as u32 + 1;
            match quote {
                Some('"') => {
                    self.push_char(line.number, col, c);
                    if c == '\\' && i + 1 < chars.len() {
                        self.push_char(line.number, col + 1, chars[i + 1]);
                        i += 1;
                    } else if c == '"' {
                        quote = None;
                    }
                }
                Some(opening) => {
                    self.push_char(line.number, col, c);
                    if c == closing_of(opening) {
                        quote = None;
                    }
                }
                None => {
                    let rest_blank = chars[i + 1..].iter().all(|c| is_space(*c));
                    let next_space = chars.get(i + 1).is_none_or(|c| is_space(*c));
                    if c == '.' && next_space && self.pending.is_some() {
                        self.finish(false, ".", Some((line.number, col)));
                    } else if c == ':' && rest_blank && self.pending.is_some() {
                        self.finish(true, ":", Some((line.number, col)));
                        self.open_text = false;
                        return;
                    } else {
                        if c == '"' {
                            quote = Some('"');
                        } else if c == '\'' && chars[i + 1..].contains(&'\'') {
                            quote = Some('\'');
                        } else if c == OPENING_CURLY
                            && !worded_as_before()
                            && chars[i + 1..].contains(&CLOSING_CURLY)
                        {
                            quote = Some(OPENING_CURLY);
                        }
                        self.push_char(line.number, col, c);
                    }
                }
            }
            i += 1;
        }
        self.open_text = quote == Some('"') && self.pending.is_some();
        if let Some(pending) = &mut self.pending {
            let end = pending.places.last().copied().unwrap_or((line.number, 1));
            pending
                .body
                .push(if quote == Some('"') { '\n' } else { ' ' });
            pending.places.push(end);
        }
    }
}

fn closing_of(opening: char) -> char {
    match opening {
        OPENING_CURLY => CLOSING_CURLY,
        other => other,
    }
}

pub fn collapse(text: &str) -> String {
    let mut out = String::new();
    let mut in_text = false;
    let mut escaped = false;
    let mut space = false;
    for c in text.chars() {
        if in_text {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_text = false;
            }
            continue;
        }
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        if c == '"' {
            in_text = true;
        }
        out.push(c);
    }
    out
}

const BYTE_ORDER_MARK: char = '\u{feff}';

pub fn title_key(title: &str) -> String {
    let decomposed: String = title.nfd().collect();
    fold(&decomposed).nfd().collect()
}

pub fn same_title(one: &str, other: &str) -> bool {
    title_key(one) == title_key(other)
}

pub fn split_all(files: &[SourceFile]) -> (Text, Vec<Refusal>) {
    let mut text = Text::default();
    let mut refusals = Vec::new();
    let mut titles = Vec::new();
    for (file_index, file) in files.iter().enumerate() {
        text.files.push(file.name.clone());
        text.chapters.push(Chapter {
            file_index,
            title: None,
            sentences: Vec::new(),
        });
        let mut splitter = Splitter {
            file_index,
            file: &file.name,
            text: std::mem::take(&mut text),
            chapter: 0,
            numbers: Vec::new(),
            pending: None,
            refusals: Vec::new(),
            titles: std::mem::take(&mut titles),
            open_text: false,
        };
        splitter.chapter = splitter.text.chapters.len() - 1;
        splitter.numbers = vec![0; splitter.text.chapters.len()];
        let body = file
            .text
            .strip_prefix(BYTE_ORDER_MARK)
            .unwrap_or(&file.text);
        for (index, raw) in body.split('\n').enumerate() {
            let raw = raw.strip_suffix('\r').unwrap_or(raw);
            let line = Line {
                number: index as u32 + 1,
                text: raw,
            };
            if splitter.open_text {
                splitter.scan(&line, 0);
                continue;
            }
            match classify(raw) {
                LineKind::Blank => splitter.finish(false, "", None),
                LineKind::Heading(title) => splitter.heading(line.number, title, line.text),
                LineKind::Numbered(step, end) => {
                    splitter.finish(false, "", None);
                    let indent = raw.chars().take_while(|c| is_space(*c)).count();
                    let prefix: String = raw.chars().skip(indent).take(end - indent).collect();
                    splitter.start(line.number, indent as u32 + 1, Some(step), prefix);
                    splitter.scan(&line, end);
                }
                LineKind::Plain => splitter.scan(&line, 0),
            }
        }
        splitter.finish(false, "", None);
        text = splitter.text;
        titles = splitter.titles;
        refusals.extend(splitter.refusals);
    }
    (text, refusals)
}
