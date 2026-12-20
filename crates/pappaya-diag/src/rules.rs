use std::fmt;

pub const CORE: &str = "core";
pub const ENGLISH: &str = "english";
pub const EFFECTS: &str = "effects";

const CORE_TEXT: &str = include_str!("../../../spec/pappaya-v0.md");
const ENGLISH_TEXT: &str = include_str!("../../../spec/english-v0.md");

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleId {
    chapter: String,
    id: String,
}

impl RuleId {
    fn new(chapter: &str, id: &str) -> RuleId {
        RuleId {
            chapter: chapter.to_string(),
            id: id.to_string(),
        }
    }

    pub fn chapter(&self) -> &str {
        &self.chapter
    }

    pub fn id(&self) -> &str {
        &self.id
    }
}

impl fmt::Display for RuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.chapter, self.id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Chapter {
    name: String,
    rules: Vec<String>,
    reserving: Vec<String>,
    reserved: Vec<String>,
}

impl Chapter {
    fn read(name: &str, text: &str) -> Result<Chapter, DuplicateHeading> {
        let mut rules: Vec<String> = Vec::new();
        for id in text.lines().filter_map(rule_heading) {
            if rules.iter().any(|seen| seen == id) {
                return Err(DuplicateHeading {
                    chapter: name.to_string(),
                    id: id.to_string(),
                });
            }
            rules.push(id.to_string());
        }
        Ok(Chapter {
            name: name.to_string(),
            rules,
            reserving: reserved_in(text),
            reserved: Vec::new(),
        })
    }

    fn defines(&self, id: &str) -> bool {
        self.rules.iter().any(|rule| rule == id)
    }

    fn reserves(&self, id: &str) -> bool {
        self.reserved.iter().any(|rule| rule == id)
    }

    fn lookup(&self, id: &str) -> Result<RuleId, Why> {
        if self.defines(id) {
            Ok(RuleId::new(&self.name, id))
        } else if self.reserves(id) {
            Err(Why::Reserved)
        } else {
            Err(Why::Unknown)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Registry {
    chapters: Vec<Chapter>,
    reserved_chapters: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reference<'t> {
    pub source: &'t str,
    pub within: Option<&'t str>,
    pub text: &'t str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    NotAnId,
    Code,
    UnknownChapter,
    ReservedChapter,
    Unknown,
    Reserved,
    Ambiguous(Vec<RuleId>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unresolved {
    pub source: String,
    pub text: String,
    pub why: Why,
}

impl fmt::Display for Unresolved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (source, text) = (&self.source, &self.text);
        match &self.why {
            Why::NotAnId => write!(
                f,
                "{source}: `{text}` is not a rule id: a rule id is a capital letter and one or two digits, bare (`R4`) or with its chapter (`core:R4`)"
            ),
            Why::Code => write!(f, "{source}: `{text}` is a code, not a rule"),
            Why::UnknownChapter => write!(f, "{source}: `{text}` names no chapter of the registry"),
            Why::ReservedChapter => write!(
                f,
                "{source}: `{text}` names a reserved chapter, which has no rules yet"
            ),
            Why::Unknown => write!(f, "{source}: `{text}` names no rule in the registry"),
            Why::Reserved => write!(f, "{source}: `{text}` is reserved, not a rule yet"),
            Why::Ambiguous(rules) => write!(
                f,
                "{source}: bare `{text}` is a rule of more than one chapter: {}",
                listed(rules)
            ),
        }
    }
}

impl std::error::Error for Unresolved {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateHeading {
    pub chapter: String,
    pub id: String,
}

impl fmt::Display for DuplicateHeading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the {} chapter has more than one heading for `{}`",
            self.chapter, self.id
        )
    }
}

impl std::error::Error for DuplicateHeading {}

fn listed(rules: &[RuleId]) -> String {
    let names: Vec<String> = rules.iter().map(RuleId::to_string).collect();
    match names.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

impl Registry {
    pub fn shipped() -> Registry {
        Registry::read(&[(CORE, CORE_TEXT), (ENGLISH, ENGLISH_TEXT)])
            .unwrap_or_else(|duplicate| panic!("{duplicate}"))
            .with_reservations()
    }

    pub fn read(chapters: &[(&str, &str)]) -> Result<Registry, DuplicateHeading> {
        Ok(Registry {
            chapters: chapters
                .iter()
                .map(|(name, text)| Chapter::read(name, text))
                .collect::<Result<_, _>>()?,
            reserved_chapters: Vec::new(),
        })
    }

    pub fn with_reservations(mut self) -> Registry {
        for chapter in &mut self.chapters {
            if chapter.name == CORE {
                chapter.reserved = chapter.reserving.clone();
            }
        }
        self.reserved_chapters = vec![EFFECTS.to_string()];
        self
    }

    pub fn rules(&self) -> Vec<RuleId> {
        self.chapters
            .iter()
            .flat_map(|chapter| {
                chapter
                    .rules
                    .iter()
                    .map(|id| RuleId::new(&chapter.name, id))
            })
            .collect()
    }

    pub fn reserved(&self) -> Vec<RuleId> {
        self.chapters
            .iter()
            .flat_map(|chapter| {
                chapter
                    .reserved
                    .iter()
                    .map(|id| RuleId::new(&chapter.name, id))
            })
            .collect()
    }

    pub fn reserved_chapters(&self) -> &[String] {
        &self.reserved_chapters
    }

    pub fn resolve(&self, reference: &Reference<'_>) -> Result<RuleId, Unresolved> {
        let resolved = match reference.text.split_once(':') {
            Some((chapter, id)) => self.canonical(chapter, id),
            None => self.bare(reference.text, reference.within),
        };
        resolved.map_err(|why| Unresolved {
            source: reference.source.to_string(),
            text: reference.text.to_string(),
            why,
        })
    }

    fn chapter(&self, name: &str) -> Option<&Chapter> {
        self.chapters.iter().find(|chapter| chapter.name == name)
    }

    fn canonical(&self, chapter: &str, id: &str) -> Result<RuleId, Why> {
        shaped_as_rule(id)?;
        if self.reserved_chapters.iter().any(|name| name == chapter) {
            return Err(Why::ReservedChapter);
        }
        self.chapter(chapter).ok_or(Why::UnknownChapter)?.lookup(id)
    }

    fn bare(&self, id: &str, within: Option<&str>) -> Result<RuleId, Why> {
        shaped_as_rule(id)?;
        let home = within
            .and_then(|name| self.chapter(name))
            .filter(|chapter| chapter.defines(id) || chapter.reserves(id));
        if let Some(chapter) = home {
            return chapter.lookup(id);
        }
        let mut defining: Vec<RuleId> = self
            .chapters
            .iter()
            .filter(|chapter| chapter.defines(id))
            .map(|chapter| RuleId::new(&chapter.name, id))
            .collect();
        match defining.len() {
            0 if self.chapters.iter().any(|chapter| chapter.reserves(id)) => Err(Why::Reserved),
            0 => Err(Why::Unknown),
            1 => Ok(defining.remove(0)),
            _ => Err(Why::Ambiguous(defining)),
        }
    }
}

fn reserved_in(text: &str) -> Vec<String> {
    let reserving = format!("are reserved for the {EFFECTS} chapter");
    paragraphs(text)
        .iter()
        .map(|paragraph| outside_brackets(paragraph))
        .flat_map(|paragraph| {
            paragraph
                .split(". ")
                .filter_map(|sentence| sentence.split_once(&reserving))
                .flat_map(|(declared, _)| declared.split_whitespace())
                .map(|word| word.trim_matches(|c: char| !c.is_ascii_alphanumeric()))
                .filter(|word| is_rule_id(word))
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect()
}

fn paragraphs(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut words: Vec<&str> = Vec::new();
    for line in text.lines().chain([""]) {
        if line.trim().is_empty() {
            if !words.is_empty() {
                found.push(words.join(" "));
                words.clear();
            }
        } else {
            words.extend(line.split_whitespace());
        }
    }
    found
}

fn outside_brackets(text: &str) -> String {
    let mut depth = 0usize;
    let mut kept = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '(' | ')' => kept.push(' '),
            _ if depth == 0 => kept.push(c),
            _ => {}
        }
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn shaped_as_rule(id: &str) -> Result<(), Why> {
    if is_code(id) {
        Err(Why::Code)
    } else if is_rule_id(id) {
        Ok(())
    } else {
        Err(Why::NotAnId)
    }
}

fn letter_then_digits(text: &str, digits: std::ops::RangeInclusive<usize>) -> bool {
    let mut chars = text.chars();
    let letter = chars.next().is_some_and(|c| c.is_ascii_uppercase());
    let rest = chars.as_str();
    letter && digits.contains(&rest.len()) && rest.chars().all(|c| c.is_ascii_digit())
}

pub fn is_rule_id(text: &str) -> bool {
    letter_then_digits(text, 1..=2) && !text[1..].starts_with('0')
}

pub fn is_code(text: &str) -> bool {
    letter_then_digits(text, 4..=4)
}

pub fn rule_heading(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("**")?;
    let (id, after) = rest.split_at(rest.find(|c: char| c.is_whitespace() || c == '*')?);
    (is_rule_id(id) && after.contains("**")).then_some(id)
}
