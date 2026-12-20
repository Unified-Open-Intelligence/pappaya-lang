use crate::expected::{Check, CheckError, parse_check};
use crate::generate::{LengthError, check_length};
use crate::judge::MAX_WARMUP_RUNS;
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::Path;

pub use crate::generate::{MAX_GENERATED_LINES, MAX_GENERATED_LOCALS};

pub const FIELDS: [&str; 13] = [
    "program",
    "input",
    "input sha256",
    "sizes",
    "timing",
    "command",
    "unit",
    "cache",
    "operations per line",
    "check",
    "status",
    "environment",
    "bar",
];

pub const PLACEHOLDERS: [&str; 5] = ["{program}", "{binary}", "{input}", "{work}", "{size}"];
pub const MAX_TIMED_RUNS: usize = 1_000;
pub const CACHE_VARIABLE: &str = "PAPPAYA_CACHE_DIR";
pub const MAX_INPUT_LINES: u64 = 10_000_000;
pub const MAX_NESTING_DEPTH: usize = 10_000;

const ROW_EXTENSION: &str = "row";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowError {
    NotAField(String),
    UnknownField(String),
    RepeatedField(String),
    MissingField(&'static str),
    UnknownUnit(String),
    NotAWholeNumber { field: &'static str, text: String },
    BadProgram(String),
    TooFewGeneratedLines(usize),
    TooManyGeneratedLines(usize),
    BadLocalCount(usize),
    BadDepths { shallow: usize, deep: usize },
    NoInputLines,
    TooManyInputLines(u64),
    BadLineText(String),
    UnclosedPlaceholder(String),
    UnknownPlaceholder(String),
    EmptyCommand,
    UnknownCache(String),
    BadEnvironment(String),
    ReservedVariable(String),
    BadStatus(String),
    BadBar(String),
    BadDigest(String),
    BadSizes(String),
    BadTiming(String),
    NoOperations,
    Check(CheckError),
    LinesOnlyForOperations,
    MissingCheck,
    MissingOperationsPerLine,
    OperationFieldsOutsideOperations,
    SizeWithoutBinary,
    NestedOnlyForTimes,
    InputFileWithoutPlaceholder,
    DigestWithoutInputFile,
    SizeWithoutSizes,
    TimingOutsideCommands,
}

impl fmt::Display for RowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RowError::NotAField(line) => write!(f, "`{line}` is not `field: value`"),
            RowError::UnknownField(field) => write!(f, "unknown field `{field}`"),
            RowError::RepeatedField(field) => write!(f, "gives `{field}:` more than once"),
            RowError::MissingField(field) => write!(f, "has no `{field}:` line"),
            RowError::UnknownUnit(unit) => write!(f, "unknown unit `{unit}`"),
            RowError::NotAWholeNumber { field, text } => {
                write!(f, "`{field}: {text}` is not a whole number")
            }
            RowError::BadProgram(text) => write!(
                f,
                "`program: {text}` should be a file, `generated, N lines`, `generated, N locals` or `nested negatives, N and M deep`"
            ),
            RowError::TooFewGeneratedLines(lines) => {
                write!(f, "{}", LengthError::TooShort(*lines))
            }
            RowError::TooManyGeneratedLines(lines) => {
                write!(f, "{}", LengthError::TooLong(*lines))
            }
            RowError::BadLocalCount(count) => write!(
                f,
                "`generated, {count} locals` needs from 1 to {MAX_GENERATED_LOCALS} locals"
            ),
            RowError::BadDepths { shallow, deep } => write!(
                f,
                "`nested negatives, {shallow} and {deep} deep` needs 1 <= N < M <= {MAX_NESTING_DEPTH}"
            ),
            RowError::NoInputLines => write!(f, "an input of lines needs at least one line"),
            RowError::TooManyInputLines(count) => write!(
                f,
                "an input of {count} lines is past the limit of {MAX_INPUT_LINES}"
            ),
            RowError::BadLineText(each) => write!(
                f,
                "`each {each}` should be `each its line number`, `each the line count` or `each \"TEXT\"`"
            ),
            RowError::UnclosedPlaceholder(word) => {
                write!(f, "`{word}` opens a placeholder it never closes")
            }
            RowError::UnknownPlaceholder(placeholder) => {
                write!(f, "unknown placeholder `{placeholder}`")
            }
            RowError::EmptyCommand => write!(f, "`command:` is empty"),
            RowError::UnknownCache(cache) => {
                write!(f, "unknown cache `{cache}`; use `cold` or `warm`")
            }
            RowError::BadEnvironment(text) => {
                write!(f, "`environment: {text}` should be `NAME=value`")
            }
            RowError::ReservedVariable(name) => write!(
                f,
                "`environment:` may not set {name}: the tool sets it for every row"
            ),
            RowError::BadStatus(text) => {
                write!(f, "`status: {text}` is not an exit status from 0 to 255")
            }
            RowError::BadBar(text) => write!(
                f,
                "`bar: {text}` should be `under N`, N a number above zero in the row's unit"
            ),
            RowError::BadDigest(text) => write!(
                f,
                "`input sha256: {text}` should be 64 lowercase hexadecimal digits"
            ),
            RowError::BadSizes(text) => write!(
                f,
                "`sizes: {text}` should be two or more whole numbers above zero, each larger than the one before"
            ),
            RowError::BadTiming(text) => write!(
                f,
                "`timing: {text}` should be `W warm-ups, R runs`, W at most {MAX_WARMUP_RUNS} and R from 2 to {MAX_TIMED_RUNS}"
            ),
            RowError::NoOperations => {
                write!(f, "`operations per line:` must be at least 1")
            }
            RowError::Check(error) => write!(f, "{error}"),
            RowError::LinesOnlyForOperations => write!(
                f,
                "a row in ns per operation reads lines, and only such a row does"
            ),
            RowError::MissingCheck => write!(f, "a row in ns per operation needs a `check:` line"),
            RowError::MissingOperationsPerLine => write!(
                f,
                "a row in ns per operation needs an `operations per line:` line"
            ),
            RowError::OperationFieldsOutsideOperations => write!(
                f,
                "only a row in ns per operation has `check:` and `operations per line:` lines"
            ),
            RowError::SizeWithoutBinary => write!(
                f,
                "a row in bytes measures {{binary}}, so its command must write it"
            ),
            RowError::NestedOnlyForTimes => write!(
                f,
                "a row in times runs a nested negatives program or names its sizes, never both, and only such a row does"
            ),
            RowError::InputFileWithoutPlaceholder => write!(
                f,
                "an input file is passed with {{input}}, and a row without one never uses {{input}}"
            ),
            RowError::DigestWithoutInputFile => write!(
                f,
                "`input sha256:` names the digest of an input file, so it needs one"
            ),
            RowError::SizeWithoutSizes => write!(
                f,
                "a row with `sizes:` names {{size}} in its command, and only such a row does"
            ),
            RowError::TimingOutsideCommands => {
                write!(f, "only a row in ms has a `timing:` line")
            }
        }
    }
}

impl From<CheckError> for RowError {
    fn from(error: CheckError) -> RowError {
        RowError::Check(error)
    }
}

impl From<LengthError> for RowError {
    fn from(error: LengthError) -> RowError {
        match error {
            LengthError::TooShort(lines) => RowError::TooFewGeneratedLines(lines),
            LengthError::TooLong(lines) => RowError::TooManyGeneratedLines(lines),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Milliseconds,
    NanosecondsPerOperation,
    Bytes,
    Times,
}

impl Unit {
    pub fn parse(text: &str) -> Option<Unit> {
        match text {
            "ms" => Some(Unit::Milliseconds),
            "ns per operation" => Some(Unit::NanosecondsPerOperation),
            "bytes" => Some(Unit::Bytes),
            "times" => Some(Unit::Times),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Unit::Milliseconds => "ms",
            Unit::NanosecondsPerOperation => "ns per operation",
            Unit::Bytes => "bytes",
            Unit::Times => "times",
        }
    }

    pub fn is_timed(self) -> bool {
        self != Unit::Bytes
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Program {
    File(String),
    Generated { lines: usize },
    Locals { count: usize },
    Nested { shallow: usize, deep: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LineText {
    Number,
    LineCount,
    Fixed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    None,
    File(String),
    Lines { count: u64, text: LineText },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedTiming {
    pub warmups: usize,
    pub runs: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cache {
    Shared,
    Cold,
    Warm,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: String,
    pub program: Program,
    pub input: Input,
    pub input_sha256: Option<String>,
    pub sizes: Vec<u64>,
    pub timing: Option<FixedTiming>,
    pub command: Vec<String>,
    pub unit: Unit,
    pub cache: Cache,
    pub operations_per_line: Option<u64>,
    pub check: Option<Check>,
    pub status: i32,
    pub environment: Vec<(String, String)>,
    pub bar: Option<f64>,
}

impl Row {
    pub fn uses(&self, placeholder: &str) -> bool {
        self.command.iter().any(|word| word.contains(placeholder))
    }
}

pub fn parse_row(name: &str, text: &str) -> Result<Row, RowError> {
    let fields = fields_of(text)?;
    let required = |field: &'static str| {
        fields
            .get(field)
            .cloned()
            .ok_or(RowError::MissingField(field))
    };
    let unit_text = required("unit")?;
    let unit = Unit::parse(&unit_text).ok_or(RowError::UnknownUnit(unit_text))?;
    let row = Row {
        name: name.to_string(),
        program: parse_program(&required("program")?)?,
        input: parse_input(&required("input")?)?,
        input_sha256: fields
            .get("input sha256")
            .map(|text| parse_digest(text))
            .transpose()?,
        sizes: fields
            .get("sizes")
            .map(|text| parse_sizes(text))
            .transpose()?
            .unwrap_or_default(),
        timing: fields
            .get("timing")
            .map(|text| parse_timing(text))
            .transpose()?,
        command: parse_command(&required("command")?)?,
        unit,
        cache: parse_cache(fields.get("cache").map(String::as_str))?,
        operations_per_line: fields
            .get("operations per line")
            .map(|text| parse_operations(text))
            .transpose()?,
        check: fields
            .get("check")
            .map(|text| parse_check(text))
            .transpose()?,
        status: fields
            .get("status")
            .map(|text| parse_status(text))
            .transpose()?
            .unwrap_or(0),
        environment: fields
            .get("environment")
            .map(|text| parse_environment(text))
            .transpose()?
            .into_iter()
            .collect(),
        bar: fields.get("bar").map(|text| parse_bar(text)).transpose()?,
    };
    validate(&row)?;
    Ok(row)
}

fn fields_of(text: &str) -> Result<BTreeMap<String, String>, RowError> {
    let mut fields = BTreeMap::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let (field, value) = line
            .split_once(": ")
            .ok_or_else(|| RowError::NotAField(line.to_string()))?;
        if !FIELDS.contains(&field) {
            return Err(RowError::UnknownField(field.to_string()));
        }
        if fields
            .insert(field.to_string(), value.trim().to_string())
            .is_some()
        {
            return Err(RowError::RepeatedField(field.to_string()));
        }
    }
    Ok(fields)
}

fn parse_count<T: std::str::FromStr>(text: &str, field: &'static str) -> Result<T, RowError> {
    text.replace(',', "")
        .parse()
        .map_err(|_| RowError::NotAWholeNumber {
            field,
            text: text.to_string(),
        })
}

fn parse_operations(text: &str) -> Result<u64, RowError> {
    match parse_count(text, "operations per line")? {
        0 => Err(RowError::NoOperations),
        operations => Ok(operations),
    }
}

fn parse_status(text: &str) -> Result<i32, RowError> {
    text.parse::<u8>()
        .map(i32::from)
        .map_err(|_| RowError::BadStatus(text.to_string()))
}

fn parse_bar(text: &str) -> Result<f64, RowError> {
    text.strip_prefix("under ")
        .and_then(|limit| limit.parse::<f64>().ok())
        .filter(|limit| limit.is_finite() && *limit > 0.0)
        .ok_or_else(|| RowError::BadBar(text.to_string()))
}

fn parse_digest(text: &str) -> Result<String, RowError> {
    let digits = text.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
    if text.len() == 64 && digits {
        Ok(text.to_string())
    } else {
        Err(RowError::BadDigest(text.to_string()))
    }
}

fn parse_sizes(text: &str) -> Result<Vec<u64>, RowError> {
    let refused = || RowError::BadSizes(text.to_string());
    let sizes = text
        .split_whitespace()
        .map(|size| size.parse::<u64>().map_err(|_| refused()))
        .collect::<Result<Vec<u64>, RowError>>()?;
    let growing = sizes.windows(2).all(|pair| pair[0] < pair[1]);
    if sizes.len() < 2 || sizes[0] == 0 || !growing {
        return Err(refused());
    }
    Ok(sizes)
}

fn parse_timing(text: &str) -> Result<FixedTiming, RowError> {
    let refused = || RowError::BadTiming(text.to_string());
    let (warmups, runs) = text
        .strip_suffix(" runs")
        .and_then(|rest| rest.split_once(" warm-ups, "))
        .ok_or_else(refused)?;
    let warmups: usize = warmups.parse().map_err(|_| refused())?;
    let runs: usize = runs.parse().map_err(|_| refused())?;
    if warmups > MAX_WARMUP_RUNS || !(2..=MAX_TIMED_RUNS).contains(&runs) {
        return Err(refused());
    }
    Ok(FixedTiming { warmups, runs })
}

fn parse_program(text: &str) -> Result<Program, RowError> {
    if let Some(rest) = text.strip_prefix("generated, ") {
        if let Some(count) = rest.strip_suffix(" locals") {
            let count = parse_count(count, "program")?;
            if count == 0 || count > MAX_GENERATED_LOCALS {
                return Err(RowError::BadLocalCount(count));
            }
            return Ok(Program::Locals { count });
        }
        let lines = rest
            .strip_suffix(" lines")
            .ok_or_else(|| RowError::BadProgram(text.to_string()))?;
        let lines = parse_count(lines, "program")?;
        check_length(lines)?;
        return Ok(Program::Generated { lines });
    }
    if let Some(rest) = text.strip_prefix("nested negatives, ") {
        let (shallow, deep) = rest
            .strip_suffix(" deep")
            .and_then(|d| d.split_once(" and "))
            .ok_or_else(|| RowError::BadProgram(text.to_string()))?;
        let shallow = parse_count(shallow, "program")?;
        let deep = parse_count(deep, "program")?;
        if shallow == 0 || shallow >= deep || deep > MAX_NESTING_DEPTH {
            return Err(RowError::BadDepths { shallow, deep });
        }
        return Ok(Program::Nested { shallow, deep });
    }
    Ok(Program::File(text.to_string()))
}

fn parse_input(text: &str) -> Result<Input, RowError> {
    if text == "none" {
        return Ok(Input::None);
    }
    let Some((count, each)) = text.split_once(" lines, each ") else {
        return Ok(Input::File(text.to_string()));
    };
    let count: u64 = parse_count(count, "input")?;
    if count == 0 {
        return Err(RowError::NoInputLines);
    }
    if count > MAX_INPUT_LINES {
        return Err(RowError::TooManyInputLines(count));
    }
    let text = match each {
        "its line number" => LineText::Number,
        "the line count" => LineText::LineCount,
        _ => LineText::Fixed(
            each.strip_prefix('"')
                .and_then(|e| e.strip_suffix('"'))
                .ok_or_else(|| RowError::BadLineText(each.to_string()))?
                .to_string(),
        ),
    };
    Ok(Input::Lines { count, text })
}

fn parse_command(text: &str) -> Result<Vec<String>, RowError> {
    let words: Vec<String> = text.split_whitespace().map(str::to_string).collect();
    for word in &words {
        let mut rest = word.as_str();
        while let Some(start) = rest.find('{') {
            let end = rest[start..]
                .find('}')
                .map(|end| start + end + 1)
                .ok_or_else(|| RowError::UnclosedPlaceholder(word.clone()))?;
            let placeholder = &rest[start..end];
            if !PLACEHOLDERS.contains(&placeholder) {
                return Err(RowError::UnknownPlaceholder(placeholder.to_string()));
            }
            rest = &rest[end..];
        }
    }
    if words.is_empty() {
        return Err(RowError::EmptyCommand);
    }
    Ok(words)
}

fn parse_cache(text: Option<&str>) -> Result<Cache, RowError> {
    match text {
        None => Ok(Cache::Shared),
        Some("cold") => Ok(Cache::Cold),
        Some("warm") => Ok(Cache::Warm),
        Some(other) => Err(RowError::UnknownCache(other.to_string())),
    }
}

fn parse_environment(text: &str) -> Result<(String, String), RowError> {
    let (name, value) = text
        .split_once('=')
        .filter(|(name, _)| !name.is_empty())
        .ok_or_else(|| RowError::BadEnvironment(text.to_string()))?;
    if name == CACHE_VARIABLE {
        return Err(RowError::ReservedVariable(name.to_string()));
    }
    Ok((name.to_string(), value.to_string()))
}

fn validate(row: &Row) -> Result<(), RowError> {
    let measures_operations = row.unit == Unit::NanosecondsPerOperation;
    if measures_operations != matches!(row.input, Input::Lines { .. }) {
        return Err(RowError::LinesOnlyForOperations);
    }
    if measures_operations {
        validate_operations(row)?;
    } else if row.check.is_some() || row.operations_per_line.is_some() {
        return Err(RowError::OperationFieldsOutsideOperations);
    }
    if row.unit == Unit::Bytes && !row.uses("{binary}") {
        return Err(RowError::SizeWithoutBinary);
    }
    let nested = matches!(row.program, Program::Nested { .. });
    if (row.unit == Unit::Times) != (nested != !row.sizes.is_empty()) {
        return Err(RowError::NestedOnlyForTimes);
    }
    if row.sizes.is_empty() == row.uses("{size}") {
        return Err(RowError::SizeWithoutSizes);
    }
    if row.timing.is_some() && row.unit != Unit::Milliseconds {
        return Err(RowError::TimingOutsideCommands);
    }
    if matches!(row.input, Input::File(_)) != row.uses("{input}") {
        return Err(RowError::InputFileWithoutPlaceholder);
    }
    if row.input_sha256.is_some() && !matches!(row.input, Input::File(_)) {
        return Err(RowError::DigestWithoutInputFile);
    }
    Ok(())
}

fn validate_operations(row: &Row) -> Result<(), RowError> {
    let check = row.check.ok_or(RowError::MissingCheck)?;
    row.operations_per_line
        .ok_or(RowError::MissingOperationsPerLine)?;
    let Input::Lines { count, .. } = row.input else {
        return Err(RowError::LinesOnlyForOperations);
    };
    let doubled = count
        .checked_mul(2)
        .ok_or(RowError::TooManyInputLines(count))?;
    check.expected(count)?;
    check.expected(doubled)?;
    Ok(())
}

pub fn rows_in(root: &Path) -> Result<Vec<Row>, String> {
    let mut files = Vec::new();
    collect_row_files(root, &mut files)?;
    files.sort();
    files
        .iter()
        .map(|file| {
            let name = row_name(root, file);
            let text = fs::read_to_string(file)
                .map_err(|e| format!("cannot read {}: {e}", file.display()))?;
            parse_row(&name, &text).map_err(|reason| format!("row {name}: {reason}"))
        })
        .collect()
}

fn collect_row_files(dir: &Path, files: &mut Vec<std::path::PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("cannot list {}: {e}", dir.display()))?;
    for entry in entries {
        let found = entry
            .map_err(|e| format!("cannot list {}: {e}", dir.display()))?
            .path();
        if found.is_dir() {
            collect_row_files(&found, files)?;
        } else if found.extension().is_some_and(|ext| ext == ROW_EXTENSION) {
            files.push(found);
        }
    }
    Ok(())
}

fn row_name(root: &Path, file: &Path) -> String {
    file.strip_prefix(root)
        .unwrap_or(file)
        .with_extension("")
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}
