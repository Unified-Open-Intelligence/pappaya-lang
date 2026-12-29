use std::io::Write;
use std::num::NonZeroU32;
use std::ops::Range;
use std::sync::OnceLock;

use crate::context::{EXIT_ABORT, MAX_CALL_DEPTH};
use crate::diagnostics;
use crate::streams::standard_error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Site {
    pub line: u32,
    pub col: u32,
    pub end_line: u32,
    pub end_col: u32,
    pub written_by: Option<NonZeroU32>,
}

pub const fn site(line: u32, col: u32, end_line: u32, end_col: u32) -> Site {
    sentence_site(line, col, end_line, end_col, None)
}

pub const fn sentence_site(
    line: u32,
    col: u32,
    end_line: u32,
    end_col: u32,
    written_by: Option<NonZeroU32>,
) -> Site {
    Site {
        line,
        col,
        end_line,
        end_col,
        written_by,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Code {
    pub id: &'static str,
    pub rule: &'static str,
}

pub const INTEGER_OVERFLOW: Code = Code {
    id: "R0001",
    rule: "R1",
};
pub const INDEX_OUT_OF_RANGE: Code = Code {
    id: "R0002",
    rule: "R15",
};
pub const DIVISION_BY_ZERO: Code = Code {
    id: "R0003",
    rule: "R15",
};
pub const CALL_TOO_DEEP: Code = Code {
    id: "R0004",
    rule: "R17",
};
pub const OUTPUT_FAILED: Code = Code {
    id: "R0005",
    rule: "R18",
};
pub const CODES: [Code; 5] = [
    INTEGER_OVERFLOW,
    INDEX_OUT_OF_RANGE,
    DIVISION_BY_ZERO,
    CALL_TOO_DEEP,
    OUTPUT_FAILED,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Plus,
    Minus,
    Times,
    DividedBy,
    Remainder,
}

impl Operation {
    fn symbol(self) -> &'static str {
        match self {
            Operation::Plus => "+",
            Operation::Minus => "-",
            Operation::Times => "*",
            Operation::DividedBy => "/",
            Operation::Remainder => "%",
        }
    }

    fn in_english(self, left: i64, right: i64) -> String {
        match self {
            Operation::Plus => format!("{left} plus {right}"),
            Operation::Minus => format!("{left} minus {right}"),
            Operation::Times => format!("{left} times {right}"),
            Operation::DividedBy => format!("{left} divided by {right}"),
            Operation::Remainder => format!("the remainder of {left} divided by {right}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    NoItem {
        position: i64,
        items: usize,
    },
    NoPart {
        from: i64,
        to: i64,
        characters: usize,
    },
    Overflow {
        left: i64,
        operation: Operation,
        right: i64,
    },
    NegativeOverflow,
    AbsoluteOverflow,
    DivisionByZero,
    CallsTooDeep,
    Unwritten {
        stream: &'static str,
    },
    ResultUnwritten,
}

impl Reason {
    pub const fn code(self) -> Code {
        match self {
            Reason::Overflow { .. } | Reason::NegativeOverflow | Reason::AbsoluteOverflow => {
                INTEGER_OVERFLOW
            }
            Reason::NoItem { .. } | Reason::NoPart { .. } => INDEX_OUT_OF_RANGE,
            Reason::DivisionByZero => DIVISION_BY_ZERO,
            Reason::CallsTooDeep => CALL_TOO_DEEP,
            Reason::Unwritten { .. } | Reason::ResultUnwritten => OUTPUT_FAILED,
        }
    }

    pub fn in_strict_code(self) -> String {
        match self {
            Reason::NoItem { position, items } => {
                format!("index {position} is outside a List of {items} item(s)")
            }
            Reason::NoPart {
                from,
                to,
                characters,
            } => format!("substring({from}, {to}) is outside a String of {characters} characters"),
            Reason::Overflow {
                left,
                operation,
                right,
            } => format!("Int overflow in {left} {} {right}", operation.symbol()),
            Reason::NegativeOverflow => "negating the smallest Int overflows".into(),
            Reason::AbsoluteOverflow => "abs of the smallest Int overflows".into(),
            Reason::ResultUnwritten => "the result of `main` could not be written".into(),
            Reason::DivisionByZero | Reason::CallsTooDeep | Reason::Unwritten { .. } => {
                self.in_english()
            }
        }
    }

    pub fn in_english(self) -> String {
        match self {
            Reason::NoItem { position, items } => format!(
                "there is no item at position {position}: the list has {}",
                counted(items, "item", "items")
            ),
            Reason::NoPart {
                from,
                to,
                characters,
            } => format!(
                "there is no part from position {from} to {to}: the text has {}",
                counted(characters, "character", "characters")
            ),
            Reason::Overflow {
                left,
                operation,
                right,
            } => format!(
                "{} does not fit in a whole number",
                operation.in_english(left, right)
            ),
            Reason::NegativeOverflow => format!(
                "the negative of {} does not fit in a whole number",
                i64::MIN
            ),
            Reason::AbsoluteOverflow => {
                format!("the size of {} does not fit in a whole number", i64::MIN)
            }
            Reason::DivisionByZero => "division by zero".into(),
            Reason::CallsTooDeep => format!("calls are nested more than {MAX_CALL_DEPTH} deep"),
            Reason::Unwritten { stream } => format!("{stream} could not be written"),
            Reason::ResultUnwritten => "the program's outcome could not be written".into(),
        }
    }
}

fn counted(count: usize, one: &str, more: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { more })
}

pub fn said_abort(program: &str, written: Option<&str>, reason: Reason) -> String {
    let code = reason.code();
    let place = match written {
        Some(written) => format!("at {written}"),
        None => format!(
            "in the running program of {program}: no sentence wrote the code where it stopped"
        ),
    };
    format!(
        "{} ({}) {place}\n  {}",
        code.id,
        code.rule,
        reason.in_english()
    )
}

const TAB_STOP: usize = 8;

struct Cell {
    chars: Range<usize>,
    columns: Range<usize>,
    tab: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub number: u32,
    pub shown: &'static str,
    pub clusters: &'static [(u32, u32, u32)],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sentence {
    pub shown: &'static str,
    pub file: &'static str,
    pub chapter: Option<&'static str>,
    pub number: usize,
    pub range: Site,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source {
    pub path: &'static str,
    pub text: &'static str,
    pub lines: &'static [Line],
    pub sentences: Option<&'static [Sentence]>,
}

impl Source {
    pub(crate) fn sentence(self, at: Site) -> Option<&'static Sentence> {
        self.sentences?.get(from_one(at.written_by?.get()))
    }
}

static SOURCE: OnceLock<Source> = OnceLock::new();

pub(crate) fn remember(source: Source) {
    let _ = SOURCE.set(source);
}

#[cold]
#[inline(never)]
pub fn abort(at: Site, reason: Reason) -> ! {
    let (at, reason) = match crate::streams::deliver_stdout() {
        Ok(()) => (at, reason),
        Err(first) => (
            first,
            Reason::Unwritten {
                stream: "standard output",
            },
        ),
    };
    let source = SOURCE.get().copied().unwrap_or(Source {
        path: "",
        text: "",
        lines: &[],
        sentences: None,
    });
    if diagnostics::enabled() {
        let status = diagnostics::aborted(&mut standard_error(), source, at, reason);
        std::process::exit(i32::from(status));
    }
    let block = diagnostic_block(source, at, reason);
    let _ = writeln!(standard_error(), "{block}\n");
    std::process::exit(i32::from(EXIT_ABORT))
}

pub fn diagnostic_block(source: Source, at: Site, reason: Reason) -> String {
    match source.sentences {
        Some(_) => said_abort(source.path, source.sentence(at).map(|s| s.shown), reason),
        None => strict_block(source, at, reason),
    }
}

fn strict_block(source: Source, at: Site, reason: Reason) -> String {
    let code = reason.code();
    let heading = format!(
        "{}:{}:{}: {} ({}) {}",
        source.path,
        at.line,
        at.col,
        code.id,
        code.rule,
        reason.in_strict_code()
    );
    let Some(line_text) = source_line(source.text, at.line) else {
        return heading;
    };
    let number = at.line.to_string();
    let gutter = " ".repeat(number.len());
    let margin = gutter.len() + " | ".len();
    let (shown, marks) = match source
        .lines
        .binary_search_by_key(&at.line, |line| line.number)
    {
        Ok(found) => {
            let line = source.lines[found];
            (line.shown.to_string(), underline(measured(line), at))
        }
        Err(_) => (
            line_text.to_string(),
            underline(cells(line_text, margin), at),
        ),
    };
    format!("{heading}\n{gutter} |\n{number} | {shown}\n{gutter} | {marks}")
}

fn source_line(text: &str, line: u32) -> Option<&str> {
    let raw = text.split('\n').nth(from_one(line))?;
    Some(raw.strip_suffix('\r').unwrap_or(raw))
}

fn cells(line_text: &str, margin: usize) -> impl Iterator<Item = Cell> + '_ {
    let mut column = margin;
    line_text.chars().enumerate().map(move |(at, c)| {
        let tab = c == '\t';
        let next = if tab {
            (column / TAB_STOP + 1) * TAB_STOP
        } else {
            column + 1
        };
        let cell = Cell {
            chars: at..at + 1,
            columns: column..next,
            tab,
        };
        column = next;
        cell
    })
}

fn measured(line: Line) -> impl Iterator<Item = Cell> {
    let mut letters = line.shown.chars().enumerate();
    let mut clusters = line.clusters.iter().peekable();
    let mut column = 0;
    std::iter::from_fn(move || {
        let (at, first) = letters.next()?;
        let (chars, width) = clusters
            .next_if(|&&(start, _, _)| widened(start) == at)
            .map_or((1, 1), |&(_, chars, width)| {
                (widened(chars), widened(width))
            });
        letters
            .by_ref()
            .take(chars.saturating_sub(1))
            .for_each(drop);
        let cell = Cell {
            chars: at..at + chars,
            columns: column..column + width,
            tab: first == '\t',
        };
        column += width;
        Some(cell)
    })
}

const _: () = assert!(u32::BITS <= usize::BITS);

fn widened(count: u32) -> usize {
    count as usize
}

fn underline(cells: impl Iterator<Item = Cell>, at: Site) -> String {
    let start = from_one(at.col);
    let end = if at.end_line == at.line {
        from_one(at.end_col)
    } else {
        usize::MAX
    };
    let past_the_span = end.max(start.saturating_add(1));
    let mut indent = String::new();
    let mut marked: Option<Range<usize>> = None;
    for cell in cells.take_while(|cell| cell.chars.start < past_the_span) {
        if touches(&cell, start, end) {
            let from = marked.map_or(cell.columns.start, |marked| marked.start);
            marked = Some(from..cell.columns.end);
        } else if cell.tab {
            indent.push('\t');
        } else {
            indent.extend(std::iter::repeat_n(' ', cell.columns.len()));
        }
    }
    let marks = match marked {
        Some(marked) if start < end => marked.len().max(1),
        _ => 1,
    };
    indent.extend(std::iter::repeat_n('^', marks));
    indent
}

fn touches(cell: &Cell, start: usize, end: usize) -> bool {
    if start == end {
        cell.chars.contains(&start)
    } else {
        cell.chars.start < end && start < cell.chars.end
    }
}

fn from_one(position: u32) -> usize {
    widened(position.saturating_sub(1))
}
