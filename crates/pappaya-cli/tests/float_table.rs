mod command;
mod common;
mod root;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::LazyLock;

use common::{Scratch, text};
use pappaya_check::{BuiltinReturns, BuiltinSlot, builtin_function_names, callable_builtin, check};
use pappaya_cli::conformance::{Expectation, parse_expectation};
use pappaya_rust::build::CACHE_VARIABLE;
use pappaya_syntax::lexer::{KEYWORDS, Tok, lex};
use pappaya_syntax::parse;
use regex::Regex;
use root::repo_root;

const CORE_CHAPTER: &str = "spec/pappaya-v0.md";
const CASES: &str = "conformance/r15-numbers-and-text";
const CASE_PREFIX: &str = "float-";
const CASE_RULE: &str = "R15";
const HEADING: &str = "## Floats\n";
const HEADER_ROW: &str = "| Operation | Gives | Precision | Cases | Today |";
const SEPARATOR_ROW: &str = "|---|---|---|---|---|";
const EXACT: &str = "exact bits";
const ENFORCED: &str = "enforced";
const LITERAL: &str = "a literal (S1.7)";
const PATTERN: &str = "a literal pattern (R7)";
const PRINTING: &str = "printing (R17)";
const POINTER: &str =
    "The Float table and the paragraph above it give every operation that takes or gives a Float.";
const R15_HEADING: &str = "**R15 ";
const R16_HEADING: &str = "**R16 ";
const MOVERS: &str = "the built-in functions whose parameters or results hold values of any type, ";
const LONGEST_TOKEN: usize = 3;
const PRINTING_ROW: &str = "| printing (R17) |";
const LESS_THAN_ROW: &str = "| `a < b` | IEEE order: false when either side is NaN, and `-0.0 < 0.0` is false | exact bits | `float-ordering`, `float-nan-comparisons` | enforced |\n";
const DIVISION_ROW: &str = "| `a / b` | the exact quotient, rounded as `+` rounds; a non-zero number over zero is `inf` or `-inf` by the signs of both sides, and zero over zero is NaN | exact bits | `float-subnormals`, `float-infinity-and-nan` | enforced |\n";
const SUM_ROW: &str = "| `a + b` | the exact sum, rounded to the nearest Float, ties to even | exact bits | `float-sum`, `float-ties-to-even` | enforced |\n";
const TRUNCATE_ROW: &str =
    "| `truncate(x)` | the integer part | exact bits | `float-sum` | enforced |\n";
const TO_FLOAT_ROW: &str =
    "| `to_float(n)` | the nearest Float | exact bits | `float-sum` | enforced |\n";

static INFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^`a (\S+) b`$").expect("a pattern"));
static CALL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^`([a-z_][a-z0-9_]*)\([a-z, ]*\)`$").expect("a pattern"));
static PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^`(\S+?) ?a`$").expect("a pattern"));
static POSTFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^`a ?(\S+)`$").expect("a pattern"));
static TOLERANCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^within \d+ ulp$").expect("a pattern"));
static LATER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^not yet enforced: float(?: [a-z]+)+$").expect("a pattern"));
static CASE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^`([a-z0-9-]+)`$").expect("a pattern"));
static BUILT_IN_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"`([a-z_][a-z0-9_]*)`").expect("a pattern"));
static OPERATORS: LazyLock<BTreeSet<Operation>> = LazyLock::new(operator_operations);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Operand {
    Float,
    Int,
    Text,
    Bool,
}

impl Operand {
    const ALL: [Operand; 4] = [Operand::Float, Operand::Int, Operand::Text, Operand::Bool];

    fn value(self) -> &'static str {
        match self {
            Operand::Float => "1.5",
            Operand::Int => "1",
            Operand::Text => "\"s\"",
            Operand::Bool => "true",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum FloatSide {
    Takes,
    Gives,
    TakesAndGives,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Operation {
    Infix {
        spelling: String,
        left: Operand,
        right: Operand,
    },
    Prefix {
        spelling: String,
        operand: Operand,
    },
    Postfix {
        spelling: String,
        operand: Operand,
    },
    Literal,
    LiteralPattern,
    Printing,
    Call {
        name: String,
        float: FloatSide,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Named {
    Infix(String),
    Prefix(String),
    Postfix(String),
    Literal,
    LiteralPattern,
    Printing,
    Call(String),
}

impl Operation {
    fn infix(spelling: &str, left: Operand, right: Operand) -> Operation {
        Operation::Infix {
            spelling: spelling.to_string(),
            left,
            right,
        }
    }

    fn named(&self) -> Option<Named> {
        match self {
            Operation::Infix {
                spelling,
                left: Operand::Float,
                right: Operand::Float,
            } => Some(Named::Infix(spelling.clone())),
            Operation::Prefix {
                spelling,
                operand: Operand::Float,
            } => Some(Named::Prefix(spelling.clone())),
            Operation::Postfix {
                spelling,
                operand: Operand::Float,
            } => Some(Named::Postfix(spelling.clone())),
            Operation::Infix { .. } | Operation::Prefix { .. } | Operation::Postfix { .. } => None,
            Operation::Literal => Some(Named::Literal),
            Operation::LiteralPattern => Some(Named::LiteralPattern),
            Operation::Printing => Some(Named::Printing),
            Operation::Call { name, .. } => Some(Named::Call(name.clone())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holds {
    Float,
    AnyType,
    OtherTypes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Signature {
    name: &'static str,
    params: Vec<Holds>,
    result: Holds,
}

impl Signature {
    fn float_side(&self) -> Option<FloatSide> {
        let takes = self.params.contains(&Holds::Float);
        let gives = self.result == Holds::Float;
        match (takes, gives) {
            (true, true) => Some(FloatSide::TakesAndGives),
            (true, false) => Some(FloatSide::Takes),
            (false, true) => Some(FloatSide::Gives),
            (false, false) => None,
        }
    }

    fn moves_any_type(&self) -> bool {
        self.params.contains(&Holds::AnyType) || self.result == Holds::AnyType
    }
}

fn slot_holds(slot: BuiltinSlot) -> Holds {
    match slot {
        BuiltinSlot::ListOfAny | BuiltinSlot::ItemOfList | BuiltinSlot::StrOrList => Holds::AnyType,
        BuiltinSlot::Int
        | BuiltinSlot::Str
        | BuiltinSlot::ListOfStr
        | BuiltinSlot::Stdin
        | BuiltinSlot::Output
        | BuiltinSlot::Fs => Holds::OtherTypes,
    }
}

fn result_holds(returns: BuiltinReturns) -> Holds {
    match returns {
        BuiltinReturns::OptionOfItem => Holds::AnyType,
        BuiltinReturns::Int
        | BuiltinReturns::Str
        | BuiltinReturns::Bool
        | BuiltinReturns::Unit
        | BuiltinReturns::ListOfStr
        | BuiltinReturns::OptionOfInt
        | BuiltinReturns::LineOrIoError
        | BuiltinReturns::StrOrIoError
        | BuiltinReturns::UnitOrIoError => Holds::OtherTypes,
    }
}

fn shipped_signatures() -> Vec<Signature> {
    builtin_function_names()
        .map(|name| {
            let callable = callable_builtin(name)
                .unwrap_or_else(|| panic!("the built-in `{name}` has no signature"));
            Signature {
                name: callable.name,
                params: callable
                    .params
                    .iter()
                    .map(|(_, slot)| slot_holds(*slot))
                    .collect(),
                result: result_holds(callable.returns),
            }
        })
        .collect()
}

fn takes_a_float_only() -> Signature {
    Signature {
        name: "truncate",
        params: vec![Holds::Float],
        result: Holds::OtherTypes,
    }
}

fn gives_a_float_only() -> Signature {
    Signature {
        name: "to_float",
        params: vec![Holds::OtherTypes],
        result: Holds::Float,
    }
}

fn no_float() -> Signature {
    Signature {
        name: "twice",
        params: vec![Holds::OtherTypes],
        result: Holds::OtherTypes,
    }
}

fn moves_any_type() -> Signature {
    Signature {
        name: "first",
        params: vec![Holds::AnyType],
        result: Holds::AnyType,
    }
}

struct Language {
    operations: BTreeSet<Operation>,
    signatures: Vec<Signature>,
}

impl Language {
    fn shipped() -> Language {
        let mut operations = OPERATORS.clone();
        operations.insert(Operation::Printing);
        if checks("function main() {\n    let a = 1.5;\n}\n") {
            operations.insert(Operation::Literal);
        }
        if checks(
            "function main() {\n    let a = 1.5;\n    match a {\n        1.5 => {}\n        _ => {}\n    }\n}\n",
        ) {
            operations.insert(Operation::LiteralPattern);
        }
        Language {
            operations,
            signatures: shipped_signatures(),
        }
    }

    fn with(mut self, signature: Signature) -> Language {
        self.signatures.push(signature);
        self
    }

    fn wanted(&self) -> BTreeSet<Operation> {
        let calls = self.signatures.iter().filter_map(|signature| {
            signature.float_side().map(|float| Operation::Call {
                name: signature.name.to_string(),
                float,
            })
        });
        self.operations.iter().cloned().chain(calls).collect()
    }

    fn movers(&self) -> BTreeSet<String> {
        self.signatures
            .iter()
            .filter(|signature| signature.moves_any_type())
            .map(|signature| signature.name.to_string())
            .collect()
    }
}

fn checks(source: &str) -> bool {
    parse(source).is_ok_and(|program| check(&program).is_ok())
}

fn one_token(candidate: &str) -> bool {
    lex(candidate).is_ok_and(|tokens| {
        matches!(tokens.as_slice(), [only, end] if only.tok != Tok::Eof && end.tok == Tok::Eof)
    })
}

fn token_spellings() -> BTreeSet<String> {
    let punctuation: Vec<char> = (0u8..128)
        .map(char::from)
        .filter(char::is_ascii_punctuation)
        .collect();
    let mut spellings: BTreeSet<String> = KEYWORDS
        .iter()
        .map(|(word, _)| (*word).to_string())
        .collect();
    let mut candidates = vec![String::new()];
    for _ in 0..LONGEST_TOKEN {
        candidates = candidates
            .iter()
            .flat_map(|start| punctuation.iter().map(move |c| format!("{start}{c}")))
            .collect();
        spellings.extend(candidates.iter().filter(|c| one_token(c)).cloned());
    }
    spellings
}

fn binding(name: &str, operand: Operand) -> String {
    format!("    let {name} = {};\n", operand.value())
}

fn result_checks(bindings: &str, expression: &str, gives_a_float: bool) -> bool {
    let typed = if gives_a_float { ": Float" } else { "" };
    checks(&format!(
        "function main() {{\n{bindings}    let c{typed} = ({expression});\n}}\n"
    ))
}

fn found_with(operands: &[Operand], probe: impl Fn(bool) -> bool) -> bool {
    if operands.contains(&Operand::Float) {
        probe(false)
    } else {
        probe(true)
    }
}

fn operator_operations() -> BTreeSet<Operation> {
    let mut found = BTreeSet::new();
    for spelling in token_spellings() {
        for left in Operand::ALL {
            for right in Operand::ALL {
                let bindings = binding("a", left) + &binding("b", right);
                if found_with(&[left, right], |gives| {
                    result_checks(&bindings, &format!("a {spelling} b"), gives)
                }) {
                    found.insert(Operation::infix(&spelling, left, right));
                }
            }
        }
        for operand in Operand::ALL {
            let bindings = binding("a", operand);
            if found_with(&[operand], |gives| {
                result_checks(&bindings, &format!("{spelling} a"), gives)
            }) {
                found.insert(Operation::Prefix {
                    spelling: spelling.clone(),
                    operand,
                });
            }
            if found_with(&[operand], |gives| {
                result_checks(&bindings, &format!("a {spelling}"), gives)
            }) {
                found.insert(Operation::Postfix {
                    spelling: spelling.clone(),
                    operand,
                });
            }
        }
    }
    found
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Problem {
    NoPointer,
    NoSection,
    SectionTwice,
    Header,
    NoSeparator,
    RowWithoutFiveCells(String),
    UnreadableOperation(String),
    UnreadableCase { row: Named, cell: String },
    RowTwice(Named),
    NoGives(Named),
    Precision { row: Named, precision: String },
    Today { row: Named, today: String },
    EnforcedWithoutCases(Named),
    MissingCase(String),
    BadExpectation { case: String, problem: String },
    OtherRule { case: String, rule: String },
    NotAValueCase(String),
    NoRow(Operation),
    StaleRow(Named),
    UnnamedCase(String),
    NoMovers,
    MoverUnnamed(String),
    MoverNamedWrongly(String),
}

#[derive(Debug)]
struct Row {
    named: Named,
    gives: String,
    precision: String,
    cases: Vec<String>,
    today: String,
}

fn read(file: &str) -> String {
    fs::read_to_string(repo_root().join(file)).unwrap_or_else(|e| panic!("cannot read {file}: {e}"))
}

fn section(text: &str) -> Result<&str, Problem> {
    let start = match text.matches(HEADING).count() {
        0 => return Err(Problem::NoSection),
        1 => text.find(HEADING).expect("found once") + HEADING.len(),
        _ => return Err(Problem::SectionTwice),
    };
    let rest = &text[start..];
    Ok(rest.find("\n## ").map_or(rest, |end| &rest[..end]))
}

fn cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

fn named(cell: &str) -> Option<Named> {
    let captured = |pattern: &Regex| pattern.captures(cell).map(|found| found[1].to_string());
    match cell {
        LITERAL => Some(Named::Literal),
        PATTERN => Some(Named::LiteralPattern),
        PRINTING => Some(Named::Printing),
        _ => captured(&INFIX)
            .map(Named::Infix)
            .or_else(|| captured(&CALL).map(Named::Call))
            .or_else(|| captured(&PREFIX).map(Named::Prefix))
            .or_else(|| captured(&POSTFIX).map(Named::Postfix)),
    }
}

fn case_names(cell: &str) -> Result<Vec<String>, String> {
    if cell.is_empty() {
        return Ok(Vec::new());
    }
    cell.split(", ")
        .map(|name| {
            CASE_NAME
                .captures(name)
                .map(|found| found[1].to_string())
                .ok_or_else(|| name.to_string())
        })
        .collect()
}

fn rows(section: &str, problems: &mut Vec<Problem>) -> Result<Vec<Row>, Problem> {
    let lines: Vec<&str> = section
        .lines()
        .filter(|line| line.starts_with('|'))
        .collect();
    if lines.first() != Some(&HEADER_ROW) {
        return Err(Problem::Header);
    }
    if lines.get(1) != Some(&SEPARATOR_ROW) {
        problems.push(Problem::NoSeparator);
    }
    let mut found = Vec::new();
    for line in lines.iter().skip(2) {
        let row = cells(line);
        let [operation, gives, precision, cases, today] = row.as_slice() else {
            problems.push(Problem::RowWithoutFiveCells((*line).to_string()));
            continue;
        };
        let Some(named) = named(operation) else {
            problems.push(Problem::UnreadableOperation(operation.clone()));
            continue;
        };
        let cases = case_names(cases).unwrap_or_else(|cell| {
            problems.push(Problem::UnreadableCase {
                row: named.clone(),
                cell,
            });
            Vec::new()
        });
        found.push(Row {
            named,
            gives: gives.clone(),
            precision: precision.clone(),
            cases,
            today: today.clone(),
        });
    }
    Ok(found)
}

fn row_problems(row: &Row) -> Vec<Problem> {
    let mut problems = Vec::new();
    if row.gives.is_empty() {
        problems.push(Problem::NoGives(row.named.clone()));
    }
    if row.precision != EXACT && !TOLERANCE.is_match(&row.precision) {
        problems.push(Problem::Precision {
            row: row.named.clone(),
            precision: row.precision.clone(),
        });
    }
    let enforced = row.today == ENFORCED;
    if !enforced && !LATER.is_match(&row.today) {
        problems.push(Problem::Today {
            row: row.named.clone(),
            today: row.today.clone(),
        });
    }
    if enforced && row.cases.is_empty() {
        problems.push(Problem::EnforcedWithoutCases(row.named.clone()));
    }
    problems
}

fn cases_on_disk() -> BTreeSet<String> {
    fs::read_dir(repo_root().join(CASES))
        .expect("the R15 conformance folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter_map(|name| name.strip_suffix(".papx").map(str::to_string))
        .collect()
}

fn expectation_on_disk(case: &str) -> Option<String> {
    let folder = repo_root().join(CASES);
    if !folder.join(format!("{case}.papx")).is_file() {
        return None;
    }
    fs::read_to_string(folder.join(format!("{case}.expect"))).ok()
}

fn case_problem(case: &str, expectation: Option<&str>) -> Option<Problem> {
    let Some(text) = expectation else {
        return Some(Problem::MissingCase(case.to_string()));
    };
    let header = match parse_expectation(text) {
        Ok(header) => header,
        Err(problem) => {
            return Some(Problem::BadExpectation {
                case: case.to_string(),
                problem,
            });
        }
    };
    if header.rule != CASE_RULE {
        return Some(Problem::OtherRule {
            case: case.to_string(),
            rule: header.rule,
        });
    }
    match header.expect {
        Expectation::Value(_) => None,
        Expectation::Error(_)
        | Expectation::Fix(_)
        | Expectation::Abort(_)
        | Expectation::Exit(_) => Some(Problem::NotAValueCase(case.to_string())),
    }
}

fn pointer_problem(text: &str) -> Option<Problem> {
    let r15 = text
        .lines()
        .skip_while(|line| !line.starts_with(R15_HEADING))
        .take_while(|line| !line.starts_with(R16_HEADING))
        .collect::<Vec<_>>()
        .join("\n");
    (!r15.contains(POINTER)).then_some(Problem::NoPointer)
}

fn mover_problems(table: &str, language: &Language) -> Vec<Problem> {
    let Some(start) = table.find(MOVERS) else {
        return vec![Problem::NoMovers];
    };
    let rest = &table[start + MOVERS.len()..];
    let sentence = rest.find('.').map_or(rest, |end| &rest[..end]);
    let named: BTreeSet<String> = BUILT_IN_NAME
        .captures_iter(sentence)
        .map(|found| found[1].to_string())
        .collect();
    let movers = language.movers();
    movers
        .difference(&named)
        .map(|name| Problem::MoverUnnamed(name.clone()))
        .chain(
            named
                .difference(&movers)
                .map(|name| Problem::MoverNamedWrongly(name.clone())),
        )
        .collect()
}

fn problems(text: &str, language: &Language) -> Vec<Problem> {
    let mut problems: Vec<Problem> = pointer_problem(text).into_iter().collect();
    let table = match section(text) {
        Ok(table) => table,
        Err(problem) => {
            problems.push(problem);
            return problems;
        }
    };
    let rows = match rows(table, &mut problems) {
        Ok(rows) => rows,
        Err(problem) => {
            problems.push(problem);
            return problems;
        }
    };
    let mut seen = BTreeSet::new();
    for row in &rows {
        if !seen.insert(row.named.clone()) {
            problems.push(Problem::RowTwice(row.named.clone()));
        }
        problems.extend(row_problems(row));
    }
    let named_cases: BTreeSet<&String> = rows.iter().flat_map(|row| &row.cases).collect();
    problems.extend(
        named_cases
            .iter()
            .filter_map(|case| case_problem(case, expectation_on_disk(case).as_deref())),
    );
    let wanted = language.wanted();
    problems.extend(
        wanted
            .iter()
            .filter(|operation| operation.named().is_none_or(|named| !seen.contains(&named)))
            .map(|operation| Problem::NoRow(operation.clone())),
    );
    let answered: BTreeSet<Named> = wanted.iter().filter_map(Operation::named).collect();
    problems.extend(
        rows.iter()
            .filter(|row| !answered.contains(&row.named))
            .map(|row| Problem::StaleRow(row.named.clone())),
    );
    problems.extend(
        cases_on_disk()
            .into_iter()
            .filter(|case| case.starts_with(CASE_PREFIX) && !named_cases.contains(case))
            .map(Problem::UnnamedCase),
    );
    problems.extend(mover_problems(table, language));
    problems
}

fn replaced_once(text: &str, from: &str, to: &str) -> String {
    assert_eq!(
        text.matches(from).count(),
        1,
        "the chapter does not hold `{from}` exactly once"
    );
    text.replacen(from, to, 1)
}

fn with_row(text: &str, row: &str) -> String {
    replaced_once(text, PRINTING_ROW, &format!("{row}{PRINTING_ROW}"))
}

fn infix(spelling: &str) -> Operation {
    Operation::infix(spelling, Operand::Float, Operand::Float)
}

#[test]
fn every_float_operation_has_a_row_and_its_cases() {
    let found = problems(&read(CORE_CHAPTER), &Language::shipped());
    assert!(found.is_empty(), "the Float table: {found:#?}");
}

#[test]
fn the_operators_that_take_or_give_a_float_are_the_eleven_the_table_gives() {
    let mut wanted: BTreeSet<Operation> = ["+", "-", "*", "/", "==", "!=", "<", "<=", ">", ">="]
        .into_iter()
        .map(infix)
        .collect();
    wanted.insert(Operation::Prefix {
        spelling: "-".to_string(),
        operand: Operand::Float,
    });
    assert_eq!(
        *OPERATORS, wanted,
        "the operators the lexer and checker accept with a Float on either side, or giving one"
    );
}

#[test]
fn the_lexer_gives_every_operator_spelling_and_no_longer_run() {
    let spellings = token_spellings();
    for spelling in [
        "+", "-", "*", "/", "%", "==", "!=", "<=", ">=", "=>", "->", "?",
    ] {
        assert!(
            spellings.contains(spelling),
            "the lexer has no `{spelling}`"
        );
    }
    for run in ["++", "<<", "&&", "//", "==="] {
        assert!(!spellings.contains(run), "`{run}` is not one token");
    }
}

#[test]
fn an_operation_with_a_float_on_one_side_has_no_row_to_answer_it() {
    let chapter = read(CORE_CHAPTER);
    for (left, right) in [
        (Operand::Float, Operand::Int),
        (Operand::Int, Operand::Float),
    ] {
        let mut language = Language::shipped();
        let mixed = Operation::infix("+", left, right);
        language.operations.insert(mixed.clone());
        assert_eq!(problems(&chapter, &language), [Problem::NoRow(mixed)]);
    }
}

#[test]
fn a_built_in_that_takes_a_float_and_has_no_row_fails() {
    let chapter = read(CORE_CHAPTER);
    assert_eq!(
        problems(&chapter, &Language::shipped().with(takes_a_float_only())),
        [Problem::NoRow(Operation::Call {
            name: "truncate".to_string(),
            float: FloatSide::Takes,
        })]
    );
    let answered = with_row(&chapter, TRUNCATE_ROW);
    assert_eq!(
        problems(&answered, &Language::shipped().with(takes_a_float_only())),
        Vec::<Problem>::new()
    );
    assert_eq!(
        problems(&answered, &Language::shipped()),
        [Problem::StaleRow(Named::Call("truncate".to_string()))]
    );
}

#[test]
fn a_built_in_that_gives_a_float_and_has_no_row_fails() {
    let chapter = read(CORE_CHAPTER);
    assert_eq!(
        problems(&chapter, &Language::shipped().with(gives_a_float_only())),
        [Problem::NoRow(Operation::Call {
            name: "to_float".to_string(),
            float: FloatSide::Gives,
        })]
    );
    assert_eq!(
        problems(
            &with_row(&chapter, TO_FLOAT_ROW),
            &Language::shipped().with(gives_a_float_only())
        ),
        Vec::<Problem>::new()
    );
}

#[test]
fn a_built_in_with_no_float_needs_no_row() {
    assert_eq!(
        problems(&read(CORE_CHAPTER), &Language::shipped().with(no_float())),
        Vec::<Problem>::new()
    );
}

#[test]
fn a_built_in_that_holds_any_type_is_named_above_the_table() {
    let chapter = read(CORE_CHAPTER);
    assert_eq!(
        problems(&chapter, &Language::shipped().with(moves_any_type())),
        [Problem::MoverUnnamed("first".to_string())]
    );
    assert_eq!(
        problems(
            &replaced_once(
                &chapter,
                "`get`, `len` and `push`",
                "`get`, `len`, `pop` and `push`"
            ),
            &Language::shipped()
        ),
        [Problem::MoverNamedWrongly("pop".to_string())]
    );
}

#[test]
fn deleting_the_less_than_row_leaves_it_missing() {
    assert_eq!(
        problems(
            &replaced_once(&read(CORE_CHAPTER), LESS_THAN_ROW, ""),
            &Language::shipped()
        ),
        [Problem::NoRow(infix("<"))]
    );
}

#[test]
fn deleting_the_division_row_leaves_it_missing() {
    assert_eq!(
        problems(
            &replaced_once(&read(CORE_CHAPTER), DIVISION_ROW, ""),
            &Language::shipped()
        ),
        [Problem::NoRow(infix("/"))]
    );
}

#[test]
fn a_case_must_exist_cite_r15_and_return_a_value() {
    assert_eq!(
        case_problem("float-gone", None),
        Some(Problem::MissingCase("float-gone".to_string()))
    );
    assert_eq!(
        case_problem("float-elsewhere", Some("rule: R7\nexpect: value 1\n")),
        Some(Problem::OtherRule {
            case: "float-elsewhere".to_string(),
            rule: "R7".to_string(),
        })
    );
    for kind in ["abort R0003", "error E0100", "fix E0200", "exit 0"] {
        assert_eq!(
            case_problem("float-stops", Some(&format!("rule: R15\nexpect: {kind}\n"))),
            Some(Problem::NotAValueCase("float-stops".to_string())),
            "an `expect: {kind}` case"
        );
    }
    assert!(matches!(
        case_problem("float-garbled", Some("expect: value 1\n")),
        Some(Problem::BadExpectation { .. })
    ));
    assert_eq!(
        case_problem(
            "float-sum",
            Some("rule: R15\nexpect: value 0.30000000000000004\n")
        ),
        None
    );
}

#[test]
fn the_table_test_fails_for_the_right_reason_when_a_row_drifts() {
    let chapter = read(CORE_CHAPTER);
    let sum = Named::Infix("+".to_string());
    let not_equal = Named::Infix("!=".to_string());
    let mutations: Vec<(&str, String, Vec<Problem>)> = vec![
        (
            "the section deleted",
            replaced_once(&chapter, HEADING, "## Numbers\n"),
            vec![Problem::NoSection],
        ),
        (
            "the header changed",
            replaced_once(
                &chapter,
                HEADER_ROW,
                "| Operation | Gives | Accuracy | Cases | Today |",
            ),
            vec![Problem::Header],
        ),
        (
            "a row named twice",
            replaced_once(&chapter, SUM_ROW, &format!("{SUM_ROW}{SUM_ROW}")),
            vec![Problem::RowTwice(sum.clone())],
        ),
        (
            "an operation the test cannot read",
            replaced_once(&chapter, "| `a - b` |", "| a minus b |"),
            vec![
                Problem::UnreadableOperation("a minus b".to_string()),
                Problem::NoRow(infix("-")),
            ],
        ),
        (
            "an exact row given a vague precision",
            replaced_once(
                &chapter,
                "ties to even | exact bits | `float-sum`",
                "ties to even | close enough | `float-sum`",
            ),
            vec![Problem::Precision {
                row: sum.clone(),
                precision: "close enough".to_string(),
            }],
        ),
        (
            "a tolerance without its unit",
            replaced_once(
                &chapter,
                "ties to even | exact bits | `float-sum`",
                "ties to even | within 1 | `float-sum`",
            ),
            vec![Problem::Precision {
                row: sum,
                precision: "within 1".to_string(),
            }],
        ),
        (
            "a case that does not exist",
            replaced_once(
                &chapter,
                "`float-sum`, `float-ties-to-even`",
                "`float-sum`, `float-ties-to-odd`",
            ),
            vec![Problem::MissingCase("float-ties-to-odd".to_string())],
        ),
        (
            "a case from another rule's folder",
            replaced_once(
                &chapter,
                "| `float-match-pattern` |",
                "| `float-match-pattern`, `int-needs-wildcard` |",
            ),
            vec![Problem::MissingCase("int-needs-wildcard".to_string())],
        ),
        (
            "an abort case named by a row",
            replaced_once(
                &chapter,
                "| `float-match-pattern` |",
                "| `float-match-pattern`, `division-by-zero` |",
            ),
            vec![Problem::NotAValueCase("division-by-zero".to_string())],
        ),
        (
            "a case cell the test cannot read",
            replaced_once(
                &chapter,
                "| `float-match-pattern` |",
                "| float-match-pattern |",
            ),
            vec![
                Problem::UnreadableCase {
                    row: Named::LiteralPattern,
                    cell: "float-match-pattern".to_string(),
                },
                Problem::EnforcedWithoutCases(Named::LiteralPattern),
                Problem::UnnamedCase("float-match-pattern".to_string()),
            ],
        ),
        (
            "a Today cell neither enforced nor later",
            replaced_once(
                &chapter,
                "| `float-nan-comparisons` | enforced |",
                "| `float-nan-comparisons` | mostly |",
            ),
            vec![Problem::Today {
                row: not_equal.clone(),
                today: "mostly".to_string(),
            }],
        ),
        (
            "a later row without its follow-up",
            replaced_once(
                &chapter,
                "| `float-nan-comparisons` | enforced |",
                "| `float-nan-comparisons` | not yet enforced |",
            ),
            vec![Problem::Today {
                row: not_equal,
                today: "not yet enforced".to_string(),
            }],
        ),
        (
            "an enforced row with no case",
            replaced_once(
                &chapter,
                "| `float-match-pattern` | enforced |",
                "|  | enforced |",
            ),
            vec![
                Problem::EnforcedWithoutCases(Named::LiteralPattern),
                Problem::UnnamedCase("float-match-pattern".to_string()),
            ],
        ),
        (
            "a row for an operator that takes no Float",
            with_row(
                &chapter,
                "| `a % b` | the remainder | exact bits | `float-sum` | enforced |\n",
            ),
            vec![Problem::StaleRow(Named::Infix("%".to_string()))],
        ),
        (
            "a case named by no row",
            replaced_once(&chapter, "| `float-match-pattern` |", "| `float-sum` |"),
            vec![Problem::UnnamedCase("float-match-pattern".to_string())],
        ),
        (
            "R15 no longer points to the table",
            replaced_once(&chapter, POINTER, "Floats are listed below."),
            vec![Problem::NoPointer],
        ),
        (
            "a built-in that holds any type left unnamed",
            replaced_once(&chapter, "`get`, `len` and `push`", "`get` and `push`"),
            vec![Problem::MoverUnnamed("len".to_string())],
        ),
        (
            "the paragraph no longer names the built-ins that hold any type",
            replaced_once(&chapter, MOVERS, "the built-ins "),
            vec![Problem::NoMovers],
        ),
    ];
    let language = Language::shipped();
    let wrong: Vec<String> = mutations
        .into_iter()
        .filter_map(|(what, text, expected)| {
            let found = problems(&text, &language);
            (found != expected).then(|| format!("{what}: expected {expected:?}, found {found:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[derive(Debug, PartialEq, Eq)]
struct Printed {
    success: bool,
    stdout: String,
    stderr: String,
}

impl Printed {
    fn of(output: &Output) -> Printed {
        Printed {
            success: output.status.success(),
            stdout: text(&output.stdout),
            stderr: text(&output.stderr),
        }
    }
}

fn table_cases() -> BTreeSet<String> {
    let chapter = read(CORE_CHAPTER);
    let table = section(&chapter).expect("the Float table");
    let mut ignored = Vec::new();
    rows(table, &mut ignored)
        .expect("the Float table's header")
        .into_iter()
        .flat_map(|row| row.cases)
        .collect()
}

fn printed_value(case: &str) -> String {
    let expectation = expectation_on_disk(case).unwrap_or_else(|| panic!("no case `{case}`"));
    match parse_expectation(&expectation)
        .unwrap_or_else(|problem| panic!("`{case}`: {problem}"))
        .expect
    {
        Expectation::Value(value) => format!("{value}\n"),
        other => panic!("`{case}` expects {other:?}, not a value"),
    }
}

fn runs_and_builds(case: &str, cache: &Path) -> Result<(), String> {
    let scratch = Scratch::new();
    let program = format!("{case}.papx");
    scratch.file(&program, &read(&format!("{CASES}/{program}")));
    let wanted = Printed {
        success: true,
        stdout: printed_value(case),
        stderr: String::new(),
    };
    let started = |command: &mut Command| {
        command
            .current_dir(scratch.dir())
            .output()
            .map_err(|error| format!("{case}: cannot start: {error}"))
    };
    let interpreted = Printed::of(&started(command::pappaya().args(["run", &program]))?);
    let built = started(
        command::pappaya()
            .env(CACHE_VARIABLE, cache)
            .args(["build", &program, "-o", case]),
    )?;
    if !built.status.success() {
        return Err(format!("{case}: the build failed: {}", text(&built.stderr)));
    }
    let native = Printed::of(&started(&mut Command::new(scratch.dir().join(case)))?);
    for (how, printed) in [("pappaya run", interpreted), ("the native binary", native)] {
        if printed != wanted {
            return Err(format!(
                "{case} under {how}: expected {wanted:?}, found {printed:?}"
            ));
        }
    }
    Ok(())
}

#[test]
fn every_table_case_prints_its_value_when_run_and_when_built() {
    let cache = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache");
    let cases = table_cases();
    assert!(!cases.is_empty(), "the Float table names no case");
    let cache = cache.as_path();
    let failures: Vec<String> = std::thread::scope(|scope| {
        let running: Vec<_> = cases
            .iter()
            .map(|case| scope.spawn(move || runs_and_builds(case, cache)))
            .collect();
        running
            .into_iter()
            .filter_map(|run| run.join().expect("a case thread").err())
            .collect()
    });
    assert!(failures.is_empty(), "{failures:#?}");
}
