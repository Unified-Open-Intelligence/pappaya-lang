use std::collections::HashSet;
use std::ffi::OsStr;
use std::fmt::Write;
use std::ops::Range;

use pappaya_syntax::lexer;

use crate::colour::{Colour, Style};
use crate::report::on_one_line;

const CONTEXT: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edit<'a> {
    Kept(&'a str),
    Removed(&'a str),
    Added(&'a str),
}

impl Edit<'_> {
    fn in_old(self) -> bool {
        !matches!(self, Edit::Added(_))
    }

    fn in_new(self) -> bool {
        !matches!(self, Edit::Removed(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination {
    Display(Colour),
    Patch,
}

impl Destination {
    fn colour(self) -> Colour {
        match self {
            Destination::Display(colour) => colour,
            Destination::Patch => Colour::Plain,
        }
    }
}

fn label_separator(destination: Destination) -> char {
    match destination {
        Destination::Display(_) => ' ',
        Destination::Patch => '\t',
    }
}

fn needs_quoting(c: char) -> bool {
    c.is_ascii_control() || !c.is_ascii() || matches!(c, '"' | '\\')
}

fn octal_bytes(quoted: &mut String, bytes: &[u8]) {
    for byte in bytes {
        write!(quoted, "\\{byte:03o}").expect("writing to a String");
    }
}

fn header_name(label: &OsStr, destination: Destination) -> String {
    match destination {
        Destination::Display(_) => on_one_line(&label.to_string_lossy()),
        Destination::Patch => quoted_name(label),
    }
}

fn quoted_name(label: &OsStr) -> String {
    let bytes = label.as_encoded_bytes();
    let plain = bytes
        .utf8_chunks()
        .all(|chunk| chunk.invalid().is_empty() && !chunk.valid().chars().any(needs_quoting));
    if plain {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut quoted = String::from('"');
    for chunk in bytes.utf8_chunks() {
        for c in chunk.valid().chars() {
            match c {
                '\u{7}' => quoted.push_str("\\a"),
                '\u{8}' => quoted.push_str("\\b"),
                '\t' => quoted.push_str("\\t"),
                '\n' => quoted.push_str("\\n"),
                '\u{b}' => quoted.push_str("\\v"),
                '\u{c}' => quoted.push_str("\\f"),
                '\r' => quoted.push_str("\\r"),
                '"' => quoted.push_str("\\\""),
                '\\' => quoted.push_str("\\\\"),
                c if needs_quoting(c) => octal_bytes(&mut quoted, c.to_string().as_bytes()),
                c => quoted.push(c),
            }
        }
        octal_bytes(&mut quoted, chunk.invalid());
    }
    quoted.push('"');
    quoted
}

pub fn file_patch(
    old: &str,
    new: &str,
    label: impl AsRef<OsStr>,
    destination: Destination,
) -> String {
    let label = label.as_ref();
    let difference = unified(old, new, label, destination);
    if destination == Destination::Patch && new.is_empty() && !difference.is_empty() {
        let name = quoted_name(label);
        return format!("diff --git {name} {name}\n{difference}");
    }
    difference
}

pub fn unified(old: &str, new: &str, label: impl AsRef<OsStr>, destination: Destination) -> String {
    let label = header_name(label.as_ref(), destination);
    let colour = destination.colour();
    let old_lines = lines_of(old, destination);
    let new_lines = lines_of(new, destination);
    let edits = edits(&old_lines, &new_lines);
    let mut out = String::new();
    if edits.iter().all(|edit| matches!(edit, Edit::Kept(_))) {
        return out;
    }
    writeln!(
        out,
        "{}",
        colour.paint(Style::Strong, &format!("--- {label}"))
    )
    .expect("writing to a String");
    writeln!(
        out,
        "{}",
        colour.paint(
            Style::Strong,
            &format!("+++ {label}{}(formatted)", label_separator(destination))
        )
    )
    .expect("writing to a String");
    let mut place = Place::default();
    for hunk in hunks(&edits) {
        place.advance(&edits[place.at..hunk.start]);
        write_hunk(&mut out, place, &edits[hunk.clone()], destination);
        place.advance(&edits[hunk]);
    }
    out
}

pub(crate) fn changes(before: &str, old: &str, after: &str, new: &str) -> String {
    let old = old.lines().collect::<Vec<_>>();
    let new = new.lines().collect::<Vec<_>>();
    let mut output = String::new();
    let (mut left, mut right) = (1, 1);
    for edit in edits(&old, &new) {
        match edit {
            Edit::Kept(_) => {}
            Edit::Removed(line) => writeln!(output, "- {before}:{left}: {line}").unwrap(),
            Edit::Added(line) => writeln!(output, "+ {after}:{right}: {line}").unwrap(),
        }
        left += usize::from(edit.in_old());
        right += usize::from(edit.in_new());
    }
    output
}

fn edits<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<Edit<'a>> {
    let mut edits = Vec::with_capacity(old.len() + new.len());
    compare(old, new, &mut edits);
    removals_first(&mut edits);
    edits
}

fn compare<'a>(old: &[&'a str], new: &[&'a str], edits: &mut Vec<Edit<'a>>) {
    let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    edits.extend(old[..prefix].iter().map(|line| Edit::Kept(line)));
    let old_middle = &old[prefix..old.len() - suffix];
    let new_middle = &new[prefix..new.len() - suffix];
    if old_middle.is_empty() || new_middle.is_empty() || share_no_line(old_middle, new_middle) {
        edits.extend(old_middle.iter().map(|line| Edit::Removed(line)));
        edits.extend(new_middle.iter().map(|line| Edit::Added(line)));
    } else {
        let snake = middle_snake(old_middle, new_middle);
        compare(
            &old_middle[..snake.old_start],
            &new_middle[..snake.new_start],
            edits,
        );
        edits.extend(
            old_middle[snake.old_start..snake.old_end]
                .iter()
                .map(|line| Edit::Kept(line)),
        );
        compare(
            &old_middle[snake.old_end..],
            &new_middle[snake.new_end..],
            edits,
        );
    }
    edits.extend(
        old[old.len() - suffix..]
            .iter()
            .map(|line| Edit::Kept(line)),
    );
}

fn share_no_line(old: &[&str], new: &[&str]) -> bool {
    let old_lines: HashSet<&str> = old.iter().copied().collect();
    !new.iter().any(|line| old_lines.contains(line))
}

struct Snake {
    old_start: usize,
    new_start: usize,
    old_end: usize,
    new_end: usize,
}

struct Frontier {
    reach: Vec<usize>,
    offset: isize,
}

impl Frontier {
    fn new(most: usize) -> Frontier {
        Frontier {
            reach: vec![0; 2 * most + 3],
            offset: most as isize + 1,
        }
    }

    fn at(&self, diagonal: isize) -> usize {
        self.reach[(diagonal + self.offset) as usize]
    }

    fn set(&mut self, diagonal: isize, x: usize) {
        self.reach[(diagonal + self.offset) as usize] = x;
    }

    fn start(&self, diagonal: isize, round: isize) -> usize {
        if diagonal == -round
            || (diagonal != round && self.at(diagonal - 1) < self.at(diagonal + 1))
        {
            self.at(diagonal + 1)
        } else {
            self.at(diagonal - 1) + 1
        }
    }
}

fn middle_snake(old: &[&str], new: &[&str]) -> Snake {
    let (n, m) = (old.len(), new.len());
    let delta = n as isize - m as isize;
    let odd = delta % 2 != 0;
    let most = n.div_ceil(2) + m.div_ceil(2) + 1;
    let mut forward = Frontier::new(most);
    let mut backward = Frontier::new(most);
    for round in 0..=most as isize {
        for diagonal in (-round..=round).step_by(2) {
            let start = forward.start(diagonal, round);
            let mut x = start;
            while x < n
                && ((x as isize - diagonal) as usize) < m
                && old[x] == new[(x as isize - diagonal) as usize]
            {
                x += 1;
            }
            forward.set(diagonal, x);
            let mirror = delta - diagonal;
            if odd && mirror.abs() < round && x + backward.at(mirror) >= n {
                return Snake {
                    old_start: start,
                    new_start: (start as isize - diagonal) as usize,
                    old_end: x,
                    new_end: (x as isize - diagonal) as usize,
                };
            }
        }
        for diagonal in (-round..=round).step_by(2) {
            let start = backward.start(diagonal, round);
            let mut x = start;
            while x < n
                && ((x as isize - diagonal) as usize) < m
                && old[n - x - 1] == new[m - (x as isize - diagonal) as usize - 1]
            {
                x += 1;
            }
            backward.set(diagonal, x);
            let mirror = delta - diagonal;
            if !odd && mirror.abs() <= round && x + forward.at(mirror) >= n {
                return Snake {
                    old_start: n - x,
                    new_start: m - (x as isize - diagonal) as usize,
                    old_end: n - start,
                    new_end: m - (start as isize - diagonal) as usize,
                };
            }
        }
    }
    unreachable!("no middle snake within {most} rounds")
}

fn removals_first(edits: &mut [Edit<'_>]) {
    let mut at = 0;
    while at < edits.len() {
        let end = edits[at..]
            .iter()
            .position(|edit| matches!(edit, Edit::Kept(_)))
            .map_or(edits.len(), |length| at + length);
        edits[at..end].sort_by_key(|edit| matches!(edit, Edit::Added(_)));
        at = end + 1;
    }
}

fn hunks(edits: &[Edit<'_>]) -> Vec<Range<usize>> {
    let mut hunks: Vec<Range<usize>> = Vec::new();
    for (at, _) in edits
        .iter()
        .enumerate()
        .filter(|(_, edit)| !matches!(edit, Edit::Kept(_)))
    {
        let start = at.saturating_sub(CONTEXT);
        let end = (at + CONTEXT + 1).min(edits.len());
        match hunks.last_mut() {
            Some(last) if start <= last.end => last.end = end,
            _ => hunks.push(start..end),
        }
    }
    hunks
}

fn line_range(before: usize, count: usize) -> String {
    match count {
        0 => format!("{before},0"),
        1 => format!("{}", before + 1),
        _ => format!("{},{count}", before + 1),
    }
}

#[derive(Clone, Copy, Default)]
struct Place {
    at: usize,
    old_before: usize,
    new_before: usize,
}

impl Place {
    fn advance(&mut self, passed: &[Edit<'_>]) {
        self.at += passed.len();
        self.old_before += passed.iter().filter(|e| e.in_old()).count();
        self.new_before += passed.iter().filter(|e| e.in_new()).count();
    }
}

fn lines_of(text: &str, destination: Destination) -> Vec<&str> {
    match destination {
        Destination::Display(_) => editor_lines(text),
        Destination::Patch => text.split_inclusive('\n').collect(),
    }
}

fn editor_lines(text: &str) -> Vec<&str> {
    let starts: Vec<usize> = lexer::lines(text).map(|(start, _)| start).collect();
    starts
        .iter()
        .zip(starts.iter().skip(1).chain([&text.len()]))
        .map(|(&start, &end)| &text[start..end])
        .filter(|line| !line.is_empty())
        .collect()
}

fn ends_a_line(text: &str, destination: Destination) -> bool {
    match destination {
        Destination::Display(_) => text.ends_with(['\n', '\r']),
        Destination::Patch => text.ends_with('\n'),
    }
}

fn write_hunk(out: &mut String, place: Place, lines: &[Edit<'_>], destination: Destination) {
    let colour = destination.colour();
    let Place {
        old_before,
        new_before,
        ..
    } = place;
    let old_count = lines.iter().filter(|e| e.in_old()).count();
    let new_count = lines.iter().filter(|e| e.in_new()).count();
    let header = format!(
        "@@ -{} +{} @@",
        line_range(old_before, old_count),
        line_range(new_before, new_count)
    );
    writeln!(out, "{}", colour.paint(Style::Hunk, &header)).expect("writing to a String");
    for edit in lines {
        let (sign, text, style) = match *edit {
            Edit::Kept(text) => (' ', text, None),
            Edit::Removed(text) => ('-', text, Some(Style::Removed)),
            Edit::Added(text) => ('+', text, Some(Style::Added)),
        };
        let line = text.strip_suffix('\n').unwrap_or(text);
        let body = match destination {
            Destination::Display(_) => format!("{sign}{}", on_one_line(line)),
            Destination::Patch => format!("{sign}{line}"),
        };
        let painted = match style {
            Some(style) => colour.paint(style, &body),
            None => body,
        };
        writeln!(out, "{painted}").expect("writing to a String");
        if !ends_a_line(text, destination) {
            writeln!(out, "\\ No newline at end of file").expect("writing to a String");
        }
    }
}
