use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use pappaya_check::resolved::{Handle, Input, Program};
use pappaya_diag::rules::{CORE, Reference, Registry, RuleId, rule_heading};
use pappaya_diag::{Code, Diagnostic, Fix, Span};
use pappaya_interp::{Halt, Stream, SystemHost, run_main, run_program};
use pappaya_syntax::STRICT_EXTENSION;
use pappaya_syntax::lexer::lines;

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::commands::{Diagnosis, diagnose};
use crate::report::shown_path;

const EXPECT_EXTENSION: &str = "expect";
const README: &str = "README.md";
const FIX_RULE: &str = "R16";
const CODE_HEADING: &str = "Diagnostic codes";
const CODE_COLUMNS: [&str; 3] = ["Code", "Rule", "Meaning"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expectation {
    Error(Code),
    Fix(Code),
    Abort(Code),
    Value(String),
    Exit(u8),
}

impl Expectation {
    fn code(&self) -> Option<Code> {
        match self {
            Expectation::Error(code) | Expectation::Fix(code) | Expectation::Abort(code) => {
                Some(*code)
            }
            Expectation::Value(_) | Expectation::Exit(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Setup {
    pub stdin: String,
    pub args: Vec<String>,
    pub closed: Option<Stream>,
    pub unix_only: bool,
}

impl Setup {
    fn run(&self, program: &Program) -> Result<Run, String> {
        let stdout = Recorded::default();
        let stderr = Recorded::default();
        let output = |stream: Stream, recorded: &Recorded| -> Box<dyn Write> {
            if self.closed == Some(stream) {
                Box::new(Refused)
            } else {
                Box::new(recorded.clone())
            }
        };
        let host = SystemHost::with_streams(
            self.args.clone(),
            io::Cursor::new(self.stdin.clone().into_bytes()),
            output(Stream::Stdout, &stdout),
            output(Stream::Stderr, &stderr),
        );
        let asks_for_files = program.inputs().contains(&Input::Handle(Handle::Fs));
        let (host, workspace) = if asks_for_files {
            let workspace = Workspace::create_in(&std::env::temp_dir())?;
            (host.working_in(workspace.folder.clone()), Some(workspace))
        } else {
            (host, None)
        };
        Ok(Run {
            host,
            stdout,
            stderr,
            _workspace: workspace,
        })
    }
}

struct Run {
    host: SystemHost,
    stdout: Recorded,
    stderr: Recorded,
    _workspace: Option<Workspace>,
}

impl Run {
    fn wrote(&self, header: &Header) -> Result<(), String> {
        for (stream, wanted, written) in [
            ("stdout", &header.stdout, self.stdout.text()),
            ("stderr", &header.stderr, self.stderr.text()),
        ] {
            if *wanted != written {
                return Err(format!("{stream} was {written:?}, expected {wanted:?}"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
struct Recorded(Rc<RefCell<Vec<u8>>>);

impl Recorded {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.borrow()).into_owned()
    }
}

impl Write for Recorded {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Refused;

impl Write for Refused {
    fn write(&mut self, _bytes: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::ErrorKind::BrokenPipe.into())
    }
}

const WORKSPACE_ATTEMPTS: usize = 1000;

#[derive(Debug)]
pub struct Workspace {
    folder: PathBuf,
}

impl Workspace {
    pub fn create_in(parent: &Path) -> Result<Workspace, String> {
        for attempt in 0..WORKSPACE_ATTEMPTS {
            let name = format!("pappaya-conformance-{}-{attempt}", std::process::id());
            let candidate = parent.join(&name);
            let folder = std::path::absolute(&candidate)
                .map_err(|error| format!("cannot find {}: {error}", shown_path(&candidate)))?;
            match fs::create_dir(&folder) {
                Ok(()) => return Ok(Workspace { folder }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(format!("cannot make {}: {error}", shown_path(&folder))),
            }
        }
        Err(format!(
            "cannot make a workspace in {}: every name is taken",
            shown_path(parent)
        ))
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub rule: String,
    pub expect: Expectation,
    pub at: Option<(u32, u32)>,
    pub setup: Setup,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Default)]
pub struct SuiteReport {
    pub passed: Vec<PathBuf>,
    pub skipped: Vec<PathBuf>,
    pub failed: Vec<(PathBuf, String)>,
    pub untested_rules: Vec<String>,
    pub untested_codes: Vec<String>,
    pub unknown_rules: Vec<(PathBuf, String)>,
    pub code_table: Vec<String>,
}

impl SuiteReport {
    pub fn is_clean(&self) -> bool {
        self.failed.is_empty()
            && self.untested_rules.is_empty()
            && self.untested_codes.is_empty()
            && self.unknown_rules.is_empty()
            && self.code_table.is_empty()
    }
}

pub fn spec_rules(spec_text: &str) -> Vec<String> {
    spec_text
        .lines()
        .filter_map(rule_heading)
        .map(str::to_string)
        .collect()
}

fn rule_text<'s>(spec_text: &'s str, rule: &str) -> &'s str {
    let mut start = None;
    let mut offset = 0;
    for line in spec_text.split_inclusive('\n') {
        let heading = rule_heading(line).is_some() || line.starts_with("## ");
        match start {
            None if rule_heading(line) == Some(rule) => start = Some(offset),
            Some(begin) if heading => return &spec_text[begin..offset],
            _ => {}
        }
        offset += line.len();
    }
    start.map_or("", |begin| &spec_text[begin..])
}

pub fn spec_codes(spec_text: &str) -> BTreeSet<(String, String)> {
    spec_text
        .lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            match cells.as_slice() {
                ["", code, rule, _, ""] if code.len() == 5 && code.starts_with(['P', 'E', 'R']) => {
                    Some((code.to_string(), rule.to_string()))
                }
                _ => None,
            }
        })
        .collect()
}

type CodeRow = Result<(String, String, String), String>;

#[derive(Clone)]
enum Piece {
    Text(String),
    Code(String),
}

type Cell = Option<Vec<Piece>>;

fn identifier(cell: &Cell) -> Option<String> {
    let pieces = cell.as_ref()?;
    let words: Vec<&Piece> = pieces
        .iter()
        .filter(|piece| !matches!(piece, Piece::Text(text) if text.trim().is_empty()))
        .collect();
    match words.as_slice() {
        [Piece::Code(code)] => Some(code.trim().to_string()),
        _ => pieces
            .iter()
            .map(|piece| match piece {
                Piece::Text(text) => Some(text.as_str()),
                Piece::Code(_) => None,
            })
            .collect::<Option<String>>()
            .map(|text| text.trim().to_string()),
    }
}

fn rendered(cell: &Cell) -> Option<String> {
    let text: String = cell
        .as_ref()?
        .iter()
        .map(|piece| match piece {
            Piece::Text(text) => text.clone(),
            Piece::Code(code) => format!("`{code}`"),
        })
        .collect();
    Some(text.trim_ascii().to_string())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowLayout {
    pub line: Range<usize>,
    pub cells: Vec<Range<usize>>,
    pub decoded: Option<(String, String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableLayout {
    pub heading: Range<usize>,
    pub table: Range<usize>,
    pub header: Range<usize>,
    pub delimiter: Range<usize>,
    pub rows: Vec<RowLayout>,
}

struct RenderedRow {
    source: String,
    flush: bool,
    layout: RowLayout,
    cells: Vec<Cell>,
}

struct RenderedTable {
    layout: TableLayout,
    header: Option<RenderedRow>,
    rows: Vec<CodeRow>,
}

fn line_around(text: &str, at: usize) -> Range<usize> {
    let start = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
    let end = text[at..]
        .find('\n')
        .map_or(text.len(), |newline| at + newline);
    start..end
}

fn starts_with_a_pipe(text: &str, line: &Range<usize>) -> bool {
    text[line.clone()].starts_with('|')
}

pub fn code_table_layout(spec_text: &str) -> Option<TableLayout> {
    code_table(spec_text).map(|table| table.layout)
}

fn code_table(spec_text: &str) -> Option<RenderedTable> {
    let mut section: Option<Range<usize>> = None;
    let mut heading: Option<(Range<usize>, Option<String>)> = None;
    let mut table: Option<RenderedTable> = None;
    let mut row: Option<RenderedRow> = None;
    let mut cell: Option<Cell> = None;
    for (event, range) in Parser::new_ext(spec_text, Options::ENABLE_TABLES).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) if level <= HeadingLevel::H2 => {
                heading = Some((range, Some(String::new())));
            }
            Event::End(TagEnd::Heading(level)) if level <= HeadingLevel::H2 => {
                section = heading.take().and_then(|(range, text)| {
                    (level == HeadingLevel::H2 && text.as_deref() == Some(CODE_HEADING))
                        .then_some(range)
                });
            }
            Event::Text(text) if heading.is_some() => {
                if let Some((_, Some(open))) = heading.as_mut() {
                    open.push_str(&text);
                }
            }
            _ if heading.is_some() => {
                if let Some((_, text)) = heading.as_mut() {
                    *text = None;
                }
            }
            Event::Start(Tag::Table(_)) if table.is_none() => {
                if let Some(heading) = section.clone() {
                    let header = line_around(spec_text, range.start);
                    let delimiter = line_around(spec_text, (header.end + 1).min(range.end));
                    table = Some(RenderedTable {
                        layout: TableLayout {
                            heading,
                            table: range,
                            header,
                            delimiter,
                            rows: Vec::new(),
                        },
                        header: None,
                        rows: Vec::new(),
                    });
                }
            }
            Event::End(TagEnd::Table) if table.is_some() => return table,
            Event::Start(Tag::TableHead | Tag::TableRow) if table.is_some() => {
                let line = line_around(spec_text, range.start);
                row = Some(RenderedRow {
                    source: spec_text[line.clone()].trim_end().to_string(),
                    flush: line.start == range.start && starts_with_a_pipe(spec_text, &line),
                    layout: RowLayout {
                        line,
                        decoded: None,
                        cells: Vec::new(),
                    },
                    cells: Vec::new(),
                });
            }
            Event::End(TagEnd::TableHead) => {
                if let (Some(table), Some(done)) = (table.as_mut(), row.take()) {
                    table.header = Some(done);
                }
            }
            Event::End(TagEnd::TableRow) => {
                if let (Some(table), Some(done)) = (table.as_mut(), row.take()) {
                    let mut layout = done.layout;
                    if done.flush {
                        layout.decoded = code_row(&done.cells);
                    }
                    table.rows.push(layout.decoded.clone().ok_or(done.source));
                    table.layout.rows.push(layout);
                }
            }
            Event::Start(Tag::TableCell) if row.is_some() => {
                if let Some(open) = row.as_mut() {
                    open.layout.cells.push(range);
                }
                cell = Some(Some(Vec::new()));
            }
            Event::End(TagEnd::TableCell) => {
                if let (Some(open), Some(done)) = (row.as_mut(), cell.take()) {
                    open.cells.push(done);
                }
            }
            Event::Text(text) if cell.is_some() => {
                if let Some(Some(pieces)) = cell.as_mut() {
                    pieces.push(Piece::Text(text.to_string()));
                }
            }
            Event::Code(code) if cell.is_some() => {
                if let Some(Some(pieces)) = cell.as_mut() {
                    pieces.push(Piece::Code(code.to_string()));
                }
            }
            _ if cell.is_some() => cell = Some(None),
            _ => {}
        }
    }
    table
}

fn code_table_rows(spec_text: &str) -> Result<Vec<CodeRow>, String> {
    let table = code_table(spec_text).ok_or_else(|| {
        format!(
            "there is no table of {} under `## {CODE_HEADING}`",
            CODE_COLUMNS.join(", ")
        )
    })?;
    let flush_head = table.header.as_ref().is_some_and(|header| header.flush)
        && starts_with_a_pipe(spec_text, &table.layout.delimiter);
    if !flush_head {
        return Err(format!(
            "the table under `## {CODE_HEADING}` must start its header and delimiter lines with `|`"
        ));
    }
    let header: Vec<String> = table
        .header
        .iter()
        .flat_map(|header| &header.cells)
        .map(|cell| rendered(cell).unwrap_or_else(|| "(markup other than text)".to_string()))
        .collect();
    if header != CODE_COLUMNS {
        return Err(format!(
            "the table under `## {CODE_HEADING}` has the columns {}, not {}",
            header.join(", "),
            CODE_COLUMNS.join(", ")
        ));
    }
    Ok(table.rows)
}

fn code_row(cells: &[Cell]) -> Option<(String, String, String)> {
    let [code, rule, title] = cells else {
        return None;
    };
    let (code, rule, title) = (identifier(code)?, identifier(rule)?, rendered(title)?);
    let numbered = code.len() == 5
        && code.starts_with(['P', 'E', 'R'])
        && code[1..].chars().all(|c| c.is_ascii_digit());
    (numbered && !rule.is_empty() && !title.is_empty()).then_some((code, rule, title))
}

pub fn code_table_mismatches(spec_text: &str) -> Vec<String> {
    let (table, rows) = match code_table_rows(spec_text) {
        Ok(rows) => (None, rows),
        Err(problem) => (Some(problem), Vec::new()),
    };
    let (rows, malformed): (Vec<_>, Vec<_>) = rows.into_iter().partition(Result::is_ok);
    let rows: Vec<(String, String, String)> = rows.into_iter().filter_map(Result::ok).collect();
    let malformed = malformed
        .into_iter()
        .filter_map(Result::err)
        .map(|row| format!("\"{row}\" in the code table is not a row of code, rule and meaning"));
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for (code, _, _) in &rows {
        *counts.entry(code.as_str()).or_default() += 1;
    }
    let repeated = counts
        .iter()
        .filter(|(_, count)| **count > 1)
        .map(|(code, count)| format!("{code} has {count} rows in the spec"));
    let in_spec: BTreeSet<(String, String, String)> = rows.iter().cloned().collect();
    let in_checker: BTreeSet<(String, String, String)> = Code::ALL
        .iter()
        .map(|code| {
            (
                code.id().to_string(),
                code.rule().to_string(),
                code.title().to_string(),
            )
        })
        .collect();
    let only_spec = in_spec.difference(&in_checker).map(|(code, rule, title)| {
        format!("{code} {rule} \"{title}\" is in the spec but not in the checker")
    });
    let only_checker = in_checker.difference(&in_spec).map(|(code, rule, title)| {
        format!("{code} {rule} \"{title}\" is in the checker but not in the spec")
    });
    table
        .into_iter()
        .chain(malformed)
        .chain(repeated)
        .chain(only_spec)
        .chain(only_checker)
        .collect()
}

fn cites_the_right_rule(spec_text: &str, header: &Header, cited: &str) -> Result<(), String> {
    let Some(code) = header.expect.code() else {
        return Ok(());
    };
    let fix_test = matches!(header.expect, Expectation::Fix(_)) && cited == FIX_RULE;
    let own_rule = code.rule() == cited;
    if fix_test || own_rule || rule_text(spec_text, cited).contains(code.id()) {
        Ok(())
    } else {
        Err(format!(
            "{code} belongs to {}, and {} does not name it",
            code.rule(),
            header.rule
        ))
    }
}

fn parse_position(text: &str) -> Result<(u32, u32), String> {
    let invalid = || format!("`at: {text}` must be LINE:COLUMN, as in `at: 3:5`");
    let (line, col) = text.split_once(':').ok_or_else(invalid)?;
    let line = line.trim().parse().map_err(|_| invalid())?;
    let col = col.trim().parse().map_err(|_| invalid())?;
    Ok((line, col))
}

fn set_once<T>(slot: &mut Option<T>, key: &str, value: T) -> Result<(), String> {
    if slot.replace(value).is_some() {
        return Err(format!("`{key}:` appears twice"));
    }
    Ok(())
}

pub fn unescape(text: &str) -> Result<String, String> {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            plain.push(c);
            continue;
        }
        plain.push(match chars.next() {
            Some('n') => '\n',
            Some('t') => '\t',
            Some('"') => '"',
            Some('\\') => '\\',
            Some('r') => '\r',
            _ => {
                return Err(format!(
                    "`{text}` has an unknown escape; use \\n, \\r, \\t, \\\" or \\\\"
                ));
            }
        });
    }
    Ok(plain)
}

fn parse_stream(value: &str) -> Result<Stream, String> {
    match value.trim() {
        "stdout" => Ok(Stream::Stdout),
        "stderr" => Ok(Stream::Stderr),
        other => Err(format!("`closed: {other}` must be stdout or stderr")),
    }
}

#[derive(Default)]
struct Lines {
    rule: Option<String>,
    expect: Option<Expectation>,
    at: Option<(u32, u32)>,
    stdin: Option<String>,
    args: Option<Vec<String>>,
    closed: Option<Stream>,
    platform: Option<bool>,
    stdout: Option<String>,
    stderr: Option<String>,
}

pub fn parse_expectation(text: &str) -> Result<Header, String> {
    let mut lines = Lines::default();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let (key, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match key {
            "rule" => set_once(&mut lines.rule, key, value.trim().to_string())?,
            "expect" => set_once(&mut lines.expect, key, parse_expect_line(value)?)?,
            "at" => set_once(&mut lines.at, key, parse_position(value)?)?,
            "stdin" => set_once(&mut lines.stdin, key, unescape(value)?)?,
            "args" => set_once(
                &mut lines.args,
                key,
                value.split_whitespace().map(str::to_string).collect(),
            )?,
            "closed" => set_once(&mut lines.closed, key, parse_stream(value)?)?,
            "platform" => set_once(&mut lines.platform, key, parse_platform(value)?)?,
            "stdout" => set_once(&mut lines.stdout, key, unescape(value)?)?,
            "stderr" => set_once(&mut lines.stderr, key, unescape(value)?)?,
            _ => {
                return Err(format!(
                    "unknown line `{line}`; expected `rule`, `expect`, `at`, `stdin`, `args`, `closed`, `platform`, `stdout` or `stderr`"
                ));
            }
        }
    }
    let rule = lines
        .rule
        .filter(|rule| !rule.is_empty())
        .ok_or("missing `rule: ...` line")?;
    let expect = lines.expect.ok_or("missing `expect: ...` line")?;
    let checks_output = lines.stdout.is_some() || lines.stderr.is_some();
    if checks_output && !matches!(expect, Expectation::Exit(_) | Expectation::Abort(_)) {
        return Err(
            "`stdout:` and `stderr:` go only with `expect: exit` or `expect: abort`".into(),
        );
    }
    let sets_up_a_run = lines.stdin.is_some()
        || lines.args.is_some()
        || lines.closed.is_some()
        || lines.platform.is_some();
    if sets_up_a_run && matches!(expect, Expectation::Error(_) | Expectation::Fix(_)) {
        return Err(
            "`stdin:`, `args:`, `closed:` and `platform:` go only with a test that runs".into(),
        );
    }
    Ok(Header {
        rule,
        expect,
        at: lines.at,
        setup: Setup {
            stdin: lines.stdin.unwrap_or_default(),
            args: lines.args.unwrap_or_default(),
            closed: lines.closed,
            unix_only: lines.platform.unwrap_or(false),
        },
        stdout: lines.stdout.unwrap_or_default(),
        stderr: lines.stderr.unwrap_or_default(),
    })
}

fn parse_platform(value: &str) -> Result<bool, String> {
    match value.trim() {
        "unix" => Ok(true),
        other => Err(format!("unknown platform `{other}`; expected `unix`")),
    }
}

fn parse_expect_line(value: &str) -> Result<Expectation, String> {
    let (kind, rest) = value.split_once(' ').unwrap_or((value, ""));
    let code = || {
        let id = rest.trim();
        match Code::from_id(id) {
            Some(code) => Ok(code),
            None if id.is_empty() => Err(format!("`expect: {kind}` needs a code")),
            None => Err(format!("`{id}` is not a diagnostic code")),
        }
    };
    match kind {
        "error" => code().map(Expectation::Error),
        "fix" => code().map(Expectation::Fix),
        "abort" => code().map(Expectation::Abort),
        "value" if rest.is_empty() => Err("`expect: value` needs the printed value".into()),
        "value" => Ok(Expectation::Value(rest.to_string())),
        "exit" => rest
            .trim()
            .parse()
            .map(Expectation::Exit)
            .map_err(|_| format!("`expect: exit {rest}` needs a status from 0 to 255")),
        other => Err(format!(
            "unknown expectation `{other}`; use error, fix, abort, value or exit"
        )),
    }
}

fn byte_offset(source: &str, line: u32, col: u32) -> Option<usize> {
    let (line_start, text) = lines(source).nth(usize::try_from(line).ok()?.checked_sub(1)?)?;
    let chars_before = usize::try_from(col).ok()?.checked_sub(1)?;
    let within = text
        .char_indices()
        .map(|(index, _)| index)
        .chain(std::iter::once(text.len()))
        .nth(chars_before)?;
    Some(line_start + within)
}

pub fn apply_fix(source: &str, fix: &Fix) -> Result<String, String> {
    let mut edits: Vec<(usize, usize, &str)> = fix
        .edits
        .iter()
        .map(|edit| {
            let Span {
                line,
                col,
                end_line,
                end_col,
                ..
            } = edit.span;
            match (
                byte_offset(source, line, col),
                byte_offset(source, end_line, end_col),
            ) {
                (Some(start), Some(end)) if start <= end => {
                    Ok((start, end, edit.replacement.as_str()))
                }
                _ => Err(format!(
                    "the fix edits {line}:{col}, which is not in the file"
                )),
            }
        })
        .collect::<Result<_, _>>()?;
    edits.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
    let mut fixed = source.to_string();
    for (start, end, replacement) in edits {
        fixed.replace_range(start..end, replacement);
    }
    Ok(fixed)
}

fn check_position(at: Option<(u32, u32)>, span: Span) -> Result<(), String> {
    match at {
        Some(wanted) if wanted != (span.line, span.col) => Err(format!(
            "reported at {}:{}, expected {}:{}",
            span.line, span.col, wanted.0, wanted.1
        )),
        _ => Ok(()),
    }
}

fn reported(diagnostics: &[Diagnostic]) -> Vec<&'static str> {
    diagnostics.iter().map(|d| d.code.id()).collect()
}

pub fn run_case(source: &str, header: &Header) -> Result<(), String> {
    let diagnosis = diagnose(source);
    match &header.expect {
        Expectation::Error(code) | Expectation::Fix(code) => {
            diagnosed(source, &diagnosis, header, *code)
        }
        Expectation::Abort(code) => {
            let program = accepted(diagnosis)?;
            let mut run = header.setup.run(&program)?;
            match run_program(&program, &mut run.host) {
                Err(Halt::Abort(abort)) if abort.code == *code => {
                    check_position(header.at, abort.span)?;
                    run.wrote(header)
                }
                Err(halt) => Err(halted(&halt)),
                Ok(status) => Err(format!("exited with status {status}")),
            }
        }
        Expectation::Exit(status) => {
            let program = accepted(diagnosis)?;
            let mut run = header.setup.run(&program)?;
            match run_program(&program, &mut run.host) {
                Ok(found) if found == *status => run.wrote(header),
                Ok(found) => Err(format!("exited with status {found}, expected {status}")),
                Err(halt) => Err(halted(&halt)),
            }
        }
        Expectation::Value(text) => {
            let program = accepted(diagnosis)?;
            let mut run = header.setup.run(&program)?;
            match run_main(&program, &mut run.host) {
                Ok(value) if value.to_string() == *text => Ok(()),
                Ok(value) => Err(format!("returned {value}")),
                Err(halt) => Err(halted(&halt)),
            }
        }
    }
}

fn accepted(diagnosis: Diagnosis) -> Result<Program, String> {
    match diagnosis {
        Diagnosis::Accepted(program) => Ok(program),
        rejected => Err(format!(
            "expected a valid program, got {:?}",
            reported(rejected.diagnostics())
        )),
    }
}

fn diagnosed(
    source: &str,
    diagnosis: &Diagnosis,
    header: &Header,
    code: Code,
) -> Result<(), String> {
    let diagnostics = diagnosis.diagnostics();
    let [diagnostic] = diagnostics else {
        let reported = reported(diagnostics);
        return Err(format!("expected exactly one {code}, got {reported:?}"));
    };
    if diagnostic.code != code {
        return Err(format!("expected {code}, got {}", diagnostic.code));
    }
    check_position(header.at, diagnostic.span)?;
    match (&header.expect, &diagnostic.fix) {
        (Expectation::Fix(_), None) => Err(format!("{code} was reported without a fix")),
        (Expectation::Fix(_), Some(fix)) => {
            let fixed = apply_fix(source, fix)?;
            let left = reported(diagnose(&fixed).diagnostics());
            if left.is_empty() {
                Ok(())
            } else {
                Err(format!("after its fix the program still reports {left:?}"))
            }
        }
        _ => Ok(()),
    }
}

pub fn halted(halt: &Halt) -> String {
    match halt {
        Halt::Abort(abort) => format!("aborted with {}: {}", abort.code, abort.message()),
        Halt::Malformed(problem) => format!("refused as malformed: {problem}"),
    }
}

fn collect_files(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let cannot_list = |error: std::io::Error| format!("cannot list {}: {error}", shown_path(dir));
    let mut paths = fs::read_dir(dir)
        .map_err(cannot_list)?
        .map(|entry| entry.map(|entry| entry.path()).map_err(cannot_list))
        .collect::<Result<Vec<PathBuf>, String>>()?;
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_files(&path, files)?;
        } else if path.file_name().is_some_and(|name| name != README) {
            files.push(path);
        }
    }
    Ok(())
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension().is_some_and(|ext| ext == extension)
}

fn read_header(test: &Path) -> Result<Header, String> {
    let expect_path = test.with_extension(EXPECT_EXTENSION);
    let text = fs::read_to_string(&expect_path).map_err(|_| {
        format!(
            "no {} beside it",
            shown_path(Path::new(expect_path.file_name().unwrap_or_default()))
        )
    })?;
    parse_expectation(&text)
}

fn core_id(rule: &RuleId) -> Option<&str> {
    (rule.chapter() == CORE).then_some(rule.id())
}

fn run_test(test: &Path, header: &Header, spec_text: &str, cited: &str) -> Result<(), String> {
    cites_the_right_rule(spec_text, header, cited)?;
    let source = fs::read_to_string(test).map_err(|error| format!("cannot read: {error}"))?;
    run_case(&source, header)
}

pub fn run_suite(dir: &Path, spec: &Path) -> SuiteReport {
    let mut report = SuiteReport::default();
    let spec_text = fs::read_to_string(spec).unwrap_or_else(|error| {
        report
            .failed
            .push((spec.to_path_buf(), format!("cannot read the spec: {error}")));
        String::new()
    });
    let spec_rules: BTreeSet<String> = spec_rules(&spec_text).into_iter().collect();
    let registry = Registry::read(&[(CORE, &spec_text)])
        .map(Registry::with_reservations)
        .unwrap_or_else(|duplicate| {
            report
                .failed
                .push((spec.to_path_buf(), duplicate.to_string()));
            Registry::default()
        });
    if !spec_text.is_empty() {
        report.code_table = code_table_mismatches(&spec_text);
    }
    let mut files = Vec::new();
    if let Err(problem) = collect_files(dir, &mut files) {
        report.failed.push((dir.to_path_buf(), problem));
    }
    let mut cited_rules = BTreeSet::new();
    let mut cited_codes = BTreeSet::new();
    for file in &files {
        if has_extension(file, EXPECT_EXTENSION) {
            if !file.with_extension(STRICT_EXTENSION).exists() {
                report.failed.push((
                    file.clone(),
                    format!("no .{STRICT_EXTENSION} test beside it"),
                ));
            }
            continue;
        }
        if !has_extension(file, STRICT_EXTENSION) {
            report
                .failed
                .push((file.clone(), "not a conformance test file".into()));
            continue;
        }
        let header = match read_header(file) {
            Ok(header) => header,
            Err(reason) => {
                report.failed.push((file.clone(), reason));
                continue;
            }
        };
        let source = file.display().to_string();
        let cited = registry.resolve(&Reference {
            source: &source,
            within: Some(CORE),
            text: &header.rule,
        });
        let cited_id = match cited {
            Ok(rule) => {
                let id = core_id(&rule).unwrap_or(&header.rule).to_string();
                cited_rules.insert(rule);
                id
            }
            Err(_) => {
                report
                    .unknown_rules
                    .push((file.clone(), header.rule.clone()));
                header.rule.clone()
            }
        };
        if let Some(code) = header.expect.code() {
            cited_codes.insert(code);
        }
        if header.setup.unix_only && !cfg!(unix) {
            report.skipped.push(file.clone());
            continue;
        }
        match run_test(file, &header, &spec_text, &cited_id) {
            Ok(()) => report.passed.push(file.clone()),
            Err(reason) => report.failed.push((file.clone(), reason)),
        }
    }
    report.failed.sort();
    report.untested_rules = spec_rules
        .iter()
        .filter(|rule| {
            !cited_rules
                .iter()
                .any(|cited| core_id(cited) == Some(rule.as_str()))
        })
        .cloned()
        .collect();
    report.untested_codes = Code::ALL
        .iter()
        .filter(|code| !cited_codes.contains(*code))
        .map(|code| code.id().to_string())
        .collect();
    report
}
