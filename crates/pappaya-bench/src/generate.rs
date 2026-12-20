use std::fmt;
use std::iter::once;

const FUNCTION_LINES: usize = 10;
const MAIN_LINES_BESIDE_CALLS: usize = 4;
const LINES_PER_FUNCTION: usize = FUNCTION_LINES + 1;

pub const MIN_LINES: usize = LINES_PER_FUNCTION + MAIN_LINES_BESIDE_CALLS;
pub const MAX_GENERATED_LINES: usize = 1_000_000;
pub const MAX_GENERATED_LOCALS: usize = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LengthError {
    TooShort(usize),
    TooLong(usize),
}

impl fmt::Display for LengthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LengthError::TooShort(lines) => write!(
                f,
                "`generated, {lines} lines` is too short: a generated program has at least {MIN_LINES} lines"
            ),
            LengthError::TooLong(lines) => write!(
                f,
                "`generated, {lines} lines` is too long: a generated program has at most {MAX_GENERATED_LINES} lines"
            ),
        }
    }
}

pub fn check_length(lines: usize) -> Result<(), LengthError> {
    if lines < MIN_LINES {
        Err(LengthError::TooShort(lines))
    } else if lines > MAX_GENERATED_LINES {
        Err(LengthError::TooLong(lines))
    } else {
        Ok(())
    }
}

pub fn program_of_lines(lines: usize) -> Result<String, LengthError> {
    check_length(lines)?;
    let functions = (lines - MAIN_LINES_BESIDE_CALLS) / LINES_PER_FUNCTION;
    let padding = (lines - MAIN_LINES_BESIDE_CALLS) % LINES_PER_FUNCTION;
    let mut program = String::new();
    for number in 1..=functions {
        let extra = if number == functions { padding } else { 0 };
        program.push_str(&function(number, extra));
    }
    program.push_str(&main_calling(functions));
    Ok(program)
}

fn function(number: usize, extra: usize) -> String {
    let mut text = format!(
        "function step_{number}(x: Int) -> Int {{
    var total = x;
    var index = 0;
    while index < 3 {{
        total = total + index * {number};
        index = index + 1;
    }}
"
    );
    for _ in 0..extra {
        text.push_str("    total = total + 1;\n");
    }
    text.push_str("    return total % 1000;\n}\n\n");
    text
}

fn main_calling(functions: usize) -> String {
    let mut text = String::from("function main() -> Int {\n    var sum = 0;\n");
    for number in 1..=functions {
        text.push_str(&format!("    sum = sum + step_{number}(1);\n"));
    }
    text.push_str("    return sum;\n}\n");
    text
}

pub fn program_of_locals(count: usize) -> String {
    let declared = (0..count).map(|n| format!("    let v{n} = 0;\n"));
    let read = (0..count).map(|n| format!("    v{n};\n"));
    once("function main() {\n".to_string())
        .chain(declared)
        .chain(read)
        .chain(once("}\n".to_string()))
        .collect()
}

pub fn nested_negatives(depth: usize) -> String {
    format!("Say {}5.\n", "the negative of ".repeat(depth))
}
