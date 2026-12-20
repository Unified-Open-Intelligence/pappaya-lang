use std::collections::BTreeSet;
use std::fmt;
use std::ops::Range;

use crate::case::Case;

pub const HEADER: &str = "| Case | Rule | Files | Expect | What it checks |";
pub const COLUMNS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Rule,
    Files,
    Expect,
}

impl Cell {
    const GENERATED: [(Cell, usize); 3] = [(Cell::Rule, 1), (Cell::Files, 2), (Cell::Expect, 3)];

    fn made(self, case: &Case) -> String {
        match self {
            Cell::Rule => case.rule_cell(),
            Cell::Files => case.files_cell(),
            Cell::Expect => case.expect_cell(),
        }
    }
}

impl fmt::Display for Cell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Cell::Rule => "Rule",
            Cell::Files => "Files",
            Cell::Expect => "Expect",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowProblem {
    Shape {
        line: usize,
        cells: usize,
    },
    Key {
        line: usize,
        held: String,
    },
    NoCase {
        key: String,
    },
    SecondRow {
        key: String,
    },
    Cell {
        case: String,
        cell: Cell,
        held: String,
        made: String,
    },
    NoRow {
        case: String,
    },
}

impl RowProblem {
    pub fn is_generated_cell(&self) -> bool {
        matches!(self, RowProblem::Cell { .. })
    }
}

impl fmt::Display for RowProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RowProblem::Shape { line, cells } => {
                write!(f, "line {line}: a row of {cells} cells, not {COLUMNS}")
            }
            RowProblem::Key { line, held } => write!(
                f,
                "line {line}: the Case cell `{held}` is not one case name in backticks"
            ),
            RowProblem::NoCase { key } => write!(f, "the row for `{key}` names no case"),
            RowProblem::SecondRow { key } => write!(f, "`{key}`: a second row"),
            RowProblem::Cell {
                case,
                cell,
                held,
                made,
            } => write!(
                f,
                "`{case}`: the {cell} cell says {held}, the case makes {made}"
            ),
            RowProblem::NoRow { case } => write!(f, "`{case}`: a case with no row"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TableError {
    NoHeader,
    Separator { line: usize },
}

impl fmt::Display for TableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TableError::NoHeader => write!(f, "no case table headed `{HEADER}`"),
            TableError::Separator { line } => write!(
                f,
                "line {line}: the line under the case table's header is not a separator of {COLUMNS} cells"
            ),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Table {
    pub text: String,
    pub problems: Vec<RowProblem>,
}

struct Line<'t> {
    start: usize,
    content: &'t str,
}

fn lines(text: &str) -> Vec<Line<'_>> {
    let mut start = 0;
    let mut found = Vec::new();
    for piece in text.split_inclusive('\n') {
        let content = piece.strip_suffix('\n').unwrap_or(piece);
        let content = content.strip_suffix('\r').unwrap_or(content);
        found.push(Line { start, content });
        start += piece.len();
    }
    found
}

fn cell_spans(content: &str) -> Vec<Range<usize>> {
    let mut pipes = Vec::new();
    let mut escaped = false;
    for (at, byte) in content.bytes().enumerate() {
        match (escaped, byte) {
            (true, _) => escaped = false,
            (false, b'\\') => escaped = true,
            (false, b'|') => pipes.push(at),
            (false, _) => {}
        }
    }
    let mut spans: Vec<Range<usize>> = pipes.windows(2).map(|pair| pair[0] + 1..pair[1]).collect();
    let after_last = pipes.last().map_or(0, |last| last + 1);
    if !content[after_last..].trim().is_empty() {
        spans.push(after_last..content.len());
    }
    spans
}

fn trimmed(content: &str, span: &Range<usize>) -> Range<usize> {
    let cell = &content[span.clone()];
    let start = span.start + (cell.len() - cell.trim_start().len());
    let end = span.end - (cell.len() - cell.trim_end().len());
    start..end.max(start)
}

fn is_separator(content: &str) -> bool {
    let spans = cell_spans(content);
    content.starts_with('|')
        && spans.len() == COLUMNS
        && spans.iter().all(|span| {
            let cell = content[span.clone()].trim();
            let dashes = cell.trim_start_matches(':').trim_end_matches(':');
            !dashes.is_empty() && dashes.bytes().all(|byte| byte == b'-')
        })
}

fn key_of(cell: &str) -> Option<&str> {
    cell.strip_prefix('`')
        .and_then(|rest| rest.strip_suffix('`'))
        .filter(|key| !key.is_empty() && !key.contains('`'))
}

struct Edit {
    at: Range<usize>,
    text: String,
}

pub fn case_table(readme: &str, cases: &[Case]) -> Result<Table, TableError> {
    let all = lines(readme);
    let header = all
        .iter()
        .position(|line| line.content == HEADER)
        .ok_or(TableError::NoHeader)?;
    if !all
        .get(header + 1)
        .is_some_and(|line| is_separator(line.content))
    {
        return Err(TableError::Separator { line: header + 2 });
    }
    let mut problems = Vec::new();
    let mut edits = Vec::new();
    let mut listed = BTreeSet::new();
    for (index, line) in all
        .iter()
        .enumerate()
        .skip(header + 2)
        .take_while(|(_, line)| line.content.starts_with('|'))
    {
        let number = index + 1;
        let spans = cell_spans(line.content);
        if spans.len() != COLUMNS {
            problems.push(RowProblem::Shape {
                line: number,
                cells: spans.len(),
            });
            continue;
        }
        let key_cell = &line.content[trimmed(line.content, &spans[0])];
        let Some(key) = key_of(key_cell) else {
            problems.push(RowProblem::Key {
                line: number,
                held: key_cell.to_string(),
            });
            continue;
        };
        let Some(case) = cases.iter().find(|case| case.name == key) else {
            problems.push(RowProblem::NoCase {
                key: key.to_string(),
            });
            continue;
        };
        if !listed.insert(key) {
            problems.push(RowProblem::SecondRow {
                key: key.to_string(),
            });
            continue;
        }
        for (cell, column) in Cell::GENERATED {
            let value = trimmed(line.content, &spans[column]);
            let held = &line.content[value.clone()];
            let made = cell.made(case);
            if held == made {
                continue;
            }
            problems.push(RowProblem::Cell {
                case: case.name.clone(),
                cell,
                held: held.to_string(),
                made: made.clone(),
            });
            edits.push(if value.is_empty() {
                Edit {
                    at: line.start + spans[column].start..line.start + spans[column].end,
                    text: format!(" {made} "),
                }
            } else {
                Edit {
                    at: line.start + value.start..line.start + value.end,
                    text: made,
                }
            });
        }
    }
    for case in cases {
        if !listed.contains(case.name.as_str()) {
            problems.push(RowProblem::NoRow {
                case: case.name.clone(),
            });
        }
    }
    let mut text = String::with_capacity(readme.len());
    let mut kept = 0;
    for edit in edits {
        text.push_str(&readme[kept..edit.at.start]);
        text.push_str(&edit.text);
        kept = edit.at.end;
    }
    text.push_str(&readme[kept..]);
    Ok(Table { text, problems })
}
