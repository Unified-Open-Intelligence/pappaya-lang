use std::collections::HashMap;
use std::fmt::Write;
use std::path::Path;

use clap::builder::StyledStr;
use clap::error::{ContextKind, ContextValue};

use pappaya_diag::{Diagnostic, Span, unseen};
use pappaya_rust::{Excerpt, ExcerptCluster};
use pappaya_syntax::lexer::lines;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::colour::{Colour, Style};

const TAB_STOP: usize = 8;
const LINE_SEPARATOR: char = '\u{2028}';
const PARAGRAPH_SEPARATOR: char = '\u{2029}';

pub struct Excerpts<'s> {
    file: &'s Path,
    lines: Vec<&'s str>,
    measured: HashMap<usize, Measured>,
    colour: Colour,
}

struct Measured {
    shown: String,
    cells: Vec<Cell>,
}

impl<'s> Excerpts<'s> {
    pub fn painted(file: &'s Path, source: &'s str, colour: Colour) -> Excerpts<'s> {
        let lines = lines_of(source).collect();
        Excerpts {
            file,
            lines,
            measured: HashMap::new(),
            colour,
        }
    }

    pub fn block(&mut self, diagnostic: &Diagnostic) -> String {
        let index = position_index(diagnostic.span.line);
        let Some(line_text) = self.lines.get(index).copied() else {
            return heading(self.file, diagnostic, self.colour);
        };
        let measured = self.measured.entry(index).or_insert_with(|| {
            let (shown, sources) = shown_with_sources(line_text);
            let margin = margin_of(diagnostic.span.line);
            let cells = cells(&shown, &sources, margin, usize::MAX).collect();
            Measured { shown, cells }
        });
        let line = (measured.shown.as_str(), measured.cells.iter().cloned());
        render(self.file, line, diagnostic, self.colour)
    }
}

pub fn painted_block(file: &Path, source: &str, diagnostic: &Diagnostic, colour: Colour) -> String {
    let Some(line_text) = lines_of(source).nth(position_index(diagnostic.span.line)) else {
        return heading(file, diagnostic, colour);
    };
    let (shown, sources) = shown_with_sources(line_text);
    let margin = margin_of(diagnostic.span.line);
    let line = (
        shown.as_str(),
        cells(&shown, &sources, margin, past_the_span(diagnostic.span)),
    );
    render(file, line, diagnostic, colour)
}

fn lines_of(source: &str) -> impl Iterator<Item = &str> {
    lines(source).map(|(_, text)| {
        #[cfg(test)]
        tally::line_read();
        text
    })
}

fn margin_of(line: u32) -> usize {
    format!("{line} | ").len()
}

pub fn painted_blocks<'d>(
    file: &'d Path,
    source: &'d str,
    diagnostics: &'d [Diagnostic],
    colour: Colour,
) -> impl Iterator<Item = String> + 'd {
    let mut excerpts = None;
    let alone = diagnostics.len() == 1;
    diagnostics.iter().map(move |diagnostic| {
        if alone {
            return painted_block(file, source, diagnostic, colour);
        }
        excerpts
            .get_or_insert_with(|| Excerpts::painted(file, source, colour))
            .block(diagnostic)
    })
}

fn render(
    file: &Path,
    (shown_line, cells): (&str, impl Iterator<Item = Cell>),
    diagnostic: &Diagnostic,
    colour: Colour,
) -> String {
    let heading = heading(file, diagnostic, colour);
    let number = diagnostic.span.line.to_string();
    let gutter = " ".repeat(number.len());
    let bar = colour.paint(Style::Gutter, &format!("{gutter} |"));
    let numbered = colour.paint(Style::Gutter, &format!("{number} |"));
    let (indent, marks) = underline(cells, diagnostic.span);
    let mut block = format!(
        "{heading}\n{bar}\n{numbered} {shown_line}\n{bar} {indent}{}",
        colour.paint(Style::Mark, &marks)
    );
    if let Some(fix) = &diagnostic.fix {
        write!(
            block,
            "\n{gutter} {} {}",
            colour.paint(Style::Fix, "= fix:"),
            shown(&fix.message)
        )
        .expect("writing to a String");
    }
    block
}

pub fn excerpt(number: u32, line_text: &str) -> Excerpt {
    let margin = format!("{number} | ").len();
    let shown = shown(line_text);
    let letters: Vec<usize> = (0..shown.chars().count()).collect();
    let clusters = cells(&shown, &letters, margin, usize::MAX)
        .map_while(|cell| {
            Some(ExcerptCluster {
                at: u32::try_from(cell.chars.start).ok()?,
                chars: u32::try_from(cell.chars.len()).ok()?,
                width: u32::try_from(cell.columns.len()).ok()?,
            })
        })
        .collect();
    Excerpt { shown, clusters }
}

fn heading(file: &Path, diagnostic: &Diagnostic, colour: Colour) -> String {
    let Diagnostic {
        code,
        message,
        span,
        ..
    } = diagnostic;
    let place = format!("{}:{}:{}:", shown_path(file), span.line, span.col);
    let code = format!("{code} ({})", code.rule());
    format!(
        "{} {} {}",
        colour.paint(Style::Strong, &place),
        colour.paint(Style::Error, &code),
        colour.paint(Style::Strong, &shown(message))
    )
}

pub fn shown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    text.chars().for_each(|c| push_visible(&mut out, c));
    out
}

pub fn shown_usage_error(error: clap::Error) -> String {
    let rendered = with_context_as(error, &mut |text| shown(text))
        .render()
        .to_string();
    rendered
        .trim_end_matches('\n')
        .split('\n')
        .map(shown)
        .collect::<Vec<_>>()
        .join("\n")
}

const HELD: char = '\u{FFFF}';

pub fn usage_message(error: clap::Error) -> String {
    let mut held: Vec<String> = Vec::new();
    let rendered = with_context_as(error, &mut |text| {
        held.push(text.to_string());
        format!("{HELD}{}{HELD}", held.len() - 1)
    })
    .render()
    .to_string();
    let said = rendered.strip_prefix("error: ").unwrap_or(&rendered);
    let first_paragraph = said
        .lines()
        .map(str::trim)
        .take_while(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    restored(&first_paragraph, &held)
}

fn restored(marked: &str, held: &[String]) -> String {
    let mut out = String::with_capacity(marked.len());
    let mut pieces = marked.split(HELD);
    out.push_str(pieces.next().unwrap_or_default());
    while let (Some(index), Some(after)) = (pieces.next(), pieces.next()) {
        let text = index
            .parse::<usize>()
            .ok()
            .and_then(|index| held.get(index))
            .expect("a held argument is marked by its index");
        out.push_str(text);
        out.push_str(after);
    }
    out
}

fn with_context_as(mut error: clap::Error, change: &mut dyn FnMut(&str) -> String) -> clap::Error {
    let changed: Vec<(ContextKind, ContextValue)> = error
        .context()
        .filter(|(kind, _)| *kind != ContextKind::Usage)
        .map(|(kind, value)| (kind, value.clone()))
        .collect();
    for (kind, value) in changed {
        error.insert(kind, context_as(&value, change));
    }
    error
}

fn context_as(value: &ContextValue, change: &mut dyn FnMut(&str) -> String) -> ContextValue {
    match value {
        ContextValue::String(text) => ContextValue::String(change(text)),
        ContextValue::Strings(texts) => {
            ContextValue::Strings(texts.iter().map(|text| change(text)).collect())
        }
        ContextValue::StyledStr(text) => {
            ContextValue::StyledStr(StyledStr::from(change(&text.to_string())))
        }
        ContextValue::StyledStrs(texts) => ContextValue::StyledStrs(
            texts
                .iter()
                .map(|text| StyledStr::from(change(&text.to_string())))
                .collect(),
        ),
        other => other.clone(),
    }
}

pub fn shown_path(path: &Path) -> String {
    on_one_line(&path.display().to_string())
}

pub fn on_one_line(text: &str) -> String {
    const TAB_PICTURE: char = '\u{2409}';
    const LINE_SEPARATOR_PICTURE: char = '\u{2424}';
    const PARAGRAPH_SEPARATOR_PICTURE: char = '\u{00b6}';
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\t' => out.push(TAB_PICTURE),
            LINE_SEPARATOR => out.push(LINE_SEPARATOR_PICTURE),
            PARAGRAPH_SEPARATOR => out.push(PARAGRAPH_SEPARATOR_PICTURE),
            c => push_visible(&mut out, c),
        }
    }
    out
}

fn push_visible(out: &mut String, c: char) {
    #[cfg(test)]
    tally::char_mapped();
    const CONTROL_PICTURES: u32 = 0x2400;
    const DELETE_PICTURE: char = '\u{2421}';
    match c {
        '\t' => out.push(c),
        '\u{0}'..='\u{1f}' => {
            out.push(char::from_u32(CONTROL_PICTURES + u32::from(c)).expect("a control picture"))
        }
        '\u{7f}' => out.push(DELETE_PICTURE),
        c if c.is_control() => out.push_str(&format!("<U+{:04X}>", u32::from(c))),
        c if unseen_or_breaks_lines(c) => out.push(char::REPLACEMENT_CHARACTER),
        c => out.push(c),
    }
}

fn unseen_or_breaks_lines(c: char) -> bool {
    let separator = matches!(c, LINE_SEPARATOR | PARAGRAPH_SEPARATOR);
    unseen(c) || separator
}

fn past_the_span(span: Span) -> usize {
    let (start, end) = marked_range(span);
    end.max(start + 1)
}

fn marked_range(span: Span) -> (usize, usize) {
    assert!(
        span.end_line >= span.line,
        "a span ends on or after the line it starts on"
    );
    let start = position_index(span.col);
    let end = if span.end_line == span.line {
        position_index(span.end_col)
    } else {
        usize::MAX
    };
    assert!(
        end >= start,
        "a span on one line ends at or after its start"
    );
    (start, end)
}

fn underline(cells: impl Iterator<Item = Cell>, span: Span) -> (String, String) {
    let (start, end) = marked_range(span);
    let past_the_span = past_the_span(span);
    let mut indent = String::new();
    let mut marked: Option<std::ops::Range<usize>> = None;
    for cell in cells.take_while(|cell| cell.chars.start < past_the_span) {
        if cell.touches(start, end) {
            let from = marked.map_or(cell.columns.start, |marked| marked.start);
            marked = Some(from..cell.columns.end);
        } else {
            cell.indent(&mut indent);
        }
    }
    let marks = match marked {
        Some(marked) if start < end => marked.len().max(1),
        _ => 1,
    };
    (indent, "^".repeat(marks))
}

#[derive(Clone)]
struct Cell {
    chars: std::ops::Range<usize>,
    columns: std::ops::Range<usize>,
    tab: bool,
}

impl Cell {
    fn touches(&self, start: usize, end: usize) -> bool {
        if start == end {
            self.chars.contains(&start)
        } else {
            self.chars.start < end && start < self.chars.end
        }
    }

    fn indent(&self, indent: &mut String) {
        if self.tab {
            indent.push('\t');
        } else {
            indent.extend(std::iter::repeat_n(' ', self.columns.len()));
        }
    }
}

fn shown_with_sources(line_text: &str) -> (String, Vec<usize>) {
    let mut shown = String::with_capacity(line_text.len());
    let mut source_index = Vec::with_capacity(line_text.len());
    for (index, c) in line_text.chars().enumerate() {
        let before = shown.len();
        push_visible(&mut shown, c);
        let added = shown[before..].chars().count();
        source_index.extend(std::iter::repeat_n(index, added));
    }
    (shown, source_index)
}

fn cells<'s>(
    shown: &'s str,
    source_index: &'s [usize],
    margin: usize,
    before: usize,
) -> impl Iterator<Item = Cell> + 's {
    let mut shown_at = 0;
    let mut column = margin;
    shown.graphemes(true).map_while(move |cluster| {
        let length = cluster.chars().count();
        let first = source_index[shown_at];
        if first >= before {
            return None;
        }
        let last = source_index[shown_at + length - 1];
        let tab = cluster == "\t";
        let next = if tab {
            (column / TAB_STOP + 1) * TAB_STOP
        } else {
            column + measured(cluster)
        };
        shown_at += length;
        let cell = Cell {
            chars: first..last + 1,
            columns: column..next,
            tab,
        };
        column = next;
        Some(cell)
    })
}

fn measured(text: &str) -> usize {
    #[cfg(test)]
    tally::width_measured();
    text.width()
}

#[cfg(test)]
pub(crate) mod tally {
    use std::cell::Cell;

    thread_local! {
        static LINES_READ: Cell<usize> = const { Cell::new(0) };
        static WIDTHS_MEASURED: Cell<usize> = const { Cell::new(0) };
        static CHARS_MAPPED: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn char_mapped() {
        CHARS_MAPPED.set(CHARS_MAPPED.get() + 1);
    }

    pub(crate) fn mapped<T>(work: impl FnOnce() -> T) -> (T, usize) {
        CHARS_MAPPED.set(0);
        let done = work();
        (done, CHARS_MAPPED.get())
    }

    pub(super) fn line_read() {
        LINES_READ.set(LINES_READ.get() + 1);
    }

    pub(super) fn width_measured() {
        WIDTHS_MEASURED.set(WIDTHS_MEASURED.get() + 1);
    }

    pub(crate) fn counted<T>(work: impl FnOnce() -> T) -> (T, usize, usize) {
        LINES_READ.set(0);
        WIDTHS_MEASURED.set(0);
        let done = work();
        (done, LINES_READ.get(), WIDTHS_MEASURED.get())
    }
}

fn position_index(position: u32) -> usize {
    let from_zero = position
        .checked_sub(1)
        .expect("lines and columns start at 1");
    usize::try_from(from_zero).expect("a line or column fits in usize")
}

#[cfg(test)]
mod tests {
    use super::*;
    use pappaya_diag::{Code, diag};

    fn at(line: u32, col: u32) -> Diagnostic {
        let span = Span {
            line,
            col,
            end_line: line,
            end_col: col + 1,
            origin: 0,
            node: 0,
            sentence: None,
        };
        diag(Code::TypeMismatch, span, "m")
    }

    #[test]
    fn a_report_of_many_diagnostics_splits_its_source_once() {
        let lines = 50_000;
        let source: String = (0..lines).map(|n| format!("let x{n} = 1;\n")).collect();
        let diagnostics: Vec<_> = (1..=lines).rev().map(|line| at(line, 5)).collect();
        let (rendered, read, _) = tally::counted(|| {
            painted_blocks(Path::new("big.papx"), &source, &diagnostics, Colour::Plain).count()
        });
        assert_eq!(rendered, 50_000);
        assert_eq!(read, 50_001);
    }

    #[test]
    fn one_diagnostic_reads_the_source_only_as_far_as_its_line() {
        let source = "let x = 1;\n".repeat(50_000);
        for line in [1, 3] {
            let (_, read, _) = tally::counted(|| {
                painted_block(Path::new("a.papx"), &source, &at(line, 5), Colour::Plain)
            });
            assert_eq!(read, line as usize);
        }
    }

    #[test]
    fn each_cluster_is_measured_once_and_only_up_to_the_span() {
        let measures: Vec<usize> = [10, 200_000]
            .into_iter()
            .map(|marks| {
                let line = format!("a{}", "\u{301}".repeat(marks));
                let last = u32::try_from(marks + 1).expect("fits");
                let (block, _, widths) = tally::counted(|| {
                    painted_block(Path::new("a.papx"), &line, &at(1, last), Colour::Plain)
                });
                assert!(block.ends_with("\n  | ^"), "{marks}");
                widths
            })
            .collect();
        assert_eq!(measures, [1, 1]);
        for letters in [10, 200_000] {
            let line = "x".repeat(letters);
            let middle = u32::try_from(letters / 2).expect("fits");
            let (_, _, at_the_end) = tally::counted(|| {
                painted_block(
                    Path::new("a.papx"),
                    &line,
                    &at(1, middle * 2),
                    Colour::Plain,
                )
            });
            let (_, _, in_the_middle) = tally::counted(|| {
                painted_block(Path::new("a.papx"), &line, &at(1, middle), Colour::Plain)
            });
            assert_eq!(
                (at_the_end, in_the_middle),
                (letters, letters / 2),
                "{letters}"
            );
        }
    }

    #[test]
    fn a_block_maps_each_character_of_its_line_once() {
        let line = "x".repeat(1_000);
        let ((block, _, widths), mapped) = tally::mapped(|| {
            tally::counted(|| {
                painted_block(Path::new("a.papx"), &line, &at(1, 1_000), Colour::Plain)
            })
        });
        assert!(block.contains(&format!("1 | {line}\n")), "{block}");
        assert_eq!(widths, 1_000);
        assert_eq!(mapped, line.len() + "a.papx".len() + "m".len());
    }

    #[test]
    fn many_diagnostics_on_one_long_line_measure_its_clusters_once_per_report() {
        let line = "x".repeat(10_000);
        let diagnostics: Vec<_> = (1..=1_000).rev().map(|n| at(1, n * 10)).collect();
        let ((rendered, read, widths), mapped) = tally::mapped(|| {
            tally::counted(|| {
                painted_blocks(Path::new("a.papx"), &line, &diagnostics, Colour::Plain).count()
            })
        });
        assert_eq!((rendered, read), (1_000, 1));
        assert_eq!(widths, line.len());
        assert_eq!(mapped, line.len() + 1_000 * ("a.papx".len() + "m".len()));
    }
}
