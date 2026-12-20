use std::fs;

use pappaya_interp::EXIT_SUCCESS;
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::command::pappaya;
use crate::root::repo_root;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    Missing,
    Repeated,
    OutOfPlace,
}

pub struct Rendered {
    pub tables: Vec<Vec<Vec<String>>>,
    pub paragraphs: Vec<String>,
    pub html: Vec<String>,
}

pub fn read(relative: &str) -> String {
    fs::read_to_string(repo_root().join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn second_level_headings(text: &str) -> Vec<(String, usize)> {
    let mut found = Vec::new();
    let mut open: Option<(String, usize)> = None;
    for (event, range) in Parser::new_ext(text, Options::ENABLE_TABLES).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading {
                level: HeadingLevel::H2,
                ..
            }) => open = Some((String::new(), range.start)),
            Event::Text(words) | Event::Code(words) => {
                if let Some((title, _)) = open.as_mut() {
                    title.push_str(&words);
                }
            }
            Event::End(TagEnd::Heading(HeadingLevel::H2)) => found.extend(open.take()),
            _ => {}
        }
    }
    found
}

pub fn sections(text: &str) -> Vec<(String, &str)> {
    let headings = second_level_headings(text);
    headings
        .iter()
        .enumerate()
        .map(|(at, (title, start))| {
            let end = headings.get(at + 1).map_or(text.len(), |next| next.1);
            (title.clone(), &text[*start..end])
        })
        .collect()
}

pub fn part<'t>(
    text: &'t str,
    title: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> Result<&'t str, Placement> {
    let sections = sections(text);
    let titled: Vec<usize> = (0..sections.len())
        .filter(|&at| sections[at].0 == title)
        .collect();
    let at = match titled.as_slice() {
        [] => return Err(Placement::Missing),
        [at] => *at,
        _ => return Err(Placement::Repeated),
    };
    let named = |at: Option<usize>| {
        at.and_then(|at| sections.get(at))
            .map(|(name, _)| name.as_str())
    };
    if named(at.checked_sub(1)) != before || named(Some(at + 1)) != after {
        return Err(Placement::OutOfPlace);
    }
    Ok(sections[at].1)
}

pub fn rendered(section: &str) -> Rendered {
    let mut shown = Rendered {
        tables: Vec::new(),
        paragraphs: Vec::new(),
        html: Vec::new(),
    };
    let mut open: Option<String> = None;
    let mut in_images = 0usize;
    for event in Parser::new_ext(section, Options::ENABLE_TABLES) {
        match event {
            Event::Start(Tag::Table(_)) => shown.tables.push(Vec::new()),
            Event::Start(Tag::TableHead | Tag::TableRow) => {
                if let Some(table) = shown.tables.last_mut() {
                    table.push(Vec::new());
                }
            }
            Event::Start(Tag::TableCell | Tag::Paragraph) => open = Some(String::new()),
            Event::End(TagEnd::TableCell) => {
                let visible = open.take().unwrap_or_default().trim().to_string();
                if let Some(row) = shown.tables.last_mut().and_then(|table| table.last_mut()) {
                    row.push(visible);
                }
            }
            Event::End(TagEnd::Paragraph) => shown
                .paragraphs
                .extend(open.take().map(|visible| visible.trim().to_string())),
            Event::Start(Tag::Image { .. }) => in_images += 1,
            Event::End(TagEnd::Image) => in_images = in_images.saturating_sub(1),
            Event::Text(words) if in_images == 0 => {
                if let Some(visible) = open.as_mut() {
                    visible.push_str(&words);
                }
            }
            Event::Code(code) if in_images == 0 => {
                if let Some(visible) = open.as_mut() {
                    visible.push_str(&format!("`{code}`"));
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some(visible) = open.as_mut() {
                    visible.push(' ');
                }
            }
            Event::Html(html) | Event::InlineHtml(html) => shown.html.push(html.trim().to_string()),
            _ => {}
        }
    }
    shown
}

pub fn said_in(text: &str, phrase: &str) -> bool {
    let joined = |outside: Option<char>, inside: Option<char>| {
        outside
            .zip(inside)
            .is_some_and(|(outside, inside)| outside.is_alphanumeric() && inside.is_alphanumeric())
    };
    text.match_indices(phrase).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + phrase.len()..].chars().next();
        !joined(before, phrase.chars().next()) && !joined(after, phrase.chars().next_back())
    })
}

pub fn cell(row: &[String], at: usize) -> &str {
    row.get(at).map_or("", String::as_str)
}

pub fn rows<'r>(shown: &'r Rendered, columns: &[&str]) -> Option<&'r [Vec<String>]> {
    let headed: Vec<&Vec<Vec<String>>> = shown
        .tables
        .iter()
        .filter(|rows| {
            rows.first()
                .is_some_and(|head| head.iter().map(String::as_str).eq(columns.iter().copied()))
        })
        .collect();
    match headed.as_slice() {
        [rows] => Some(&rows[1..]),
        _ => None,
    }
}

pub fn help(words: &[&str]) -> String {
    let output = pappaya()
        .args(words)
        .arg("--help")
        .output()
        .expect("pappaya runs");
    assert_eq!(
        output.status.code(),
        Some(i32::from(EXIT_SUCCESS)),
        "{words:?} --help"
    );
    String::from_utf8(output.stdout).expect("help is text")
}

pub fn command_names() -> Vec<String> {
    help(&[])
        .lines()
        .skip_while(|line| *line != "Commands:")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(str::to_owned)
        .collect()
}
