use crate::row::LineText;
use std::fmt;

const SUM_OF_LINE_NUMBERS: &str = "the sum of the line numbers";
const ECHOED_THEN_SUM: &str = "each line echoed, then the sum of the line numbers";
const FIB_PREFIX: &str = "fib(";
const FIB_SUFFIX: &str = ") times the line count";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    SumOfLineNumbers { times: u64 },
    FibTimesLineCount { n: u32 },
    EchoedThenSum,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckError {
    Unknown(String),
    NotAWholeNumber(String),
    OutOfRange { lines: u64 },
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CheckError::Unknown(text) => write!(
                f,
                "unknown check `{text}`; use `{SUM_OF_LINE_NUMBERS}`, `{SUM_OF_LINE_NUMBERS}, K times`, `fib(N) times the line count` or `{ECHOED_THEN_SUM}`"
            ),
            CheckError::NotAWholeNumber(text) => {
                write!(f, "`{text}` in `check:` is not a whole number")
            }
            CheckError::OutOfRange { lines } => write!(
                f,
                "for {lines} lines the check value is past the range of a 64-bit Int"
            ),
        }
    }
}

impl Check {
    pub fn expected(self, lines: u64) -> Result<i64, CheckError> {
        let out_of_range = CheckError::OutOfRange { lines };
        let count = i128::from(lines);
        let value = match self {
            Check::SumOfLineNumbers { times } => {
                sum_of_line_numbers(count).and_then(|sum| sum.checked_mul(i128::from(times)))
            }
            Check::FibTimesLineCount { n } => fib(n).and_then(|f| f.checked_mul(count)),
            Check::EchoedThenSum => sum_of_line_numbers(count),
        };
        value
            .and_then(|value| i64::try_from(value).ok())
            .ok_or(out_of_range)
    }
}

fn sum_of_line_numbers(count: i128) -> Option<i128> {
    count.checked_mul(count + 1).map(|product| product / 2)
}

fn fib(n: u32) -> Option<i128> {
    let (mut current, mut next) = (0i128, 1i128);
    for _ in 0..n {
        (current, next) = (next, current.checked_add(next)?);
    }
    Some(current)
}

pub fn parse_check(text: &str) -> Result<Check, CheckError> {
    if text == SUM_OF_LINE_NUMBERS {
        return Ok(Check::SumOfLineNumbers { times: 1 });
    }
    if text == ECHOED_THEN_SUM {
        return Ok(Check::EchoedThenSum);
    }
    if let Some(times) = text
        .strip_prefix(SUM_OF_LINE_NUMBERS)
        .and_then(|rest| rest.strip_prefix(", "))
        .and_then(|rest| rest.strip_suffix(" times"))
    {
        let times = times
            .parse()
            .map_err(|_| CheckError::NotAWholeNumber(times.to_string()))?;
        return Ok(Check::SumOfLineNumbers { times });
    }
    if let Some(n) = text
        .strip_prefix(FIB_PREFIX)
        .and_then(|rest| rest.strip_suffix(FIB_SUFFIX))
    {
        let n = n
            .parse()
            .map_err(|_| CheckError::NotAWholeNumber(n.to_string()))?;
        return Ok(Check::FibTimesLineCount { n });
    }
    Err(CheckError::Unknown(text.to_string()))
}

pub fn line_text(text: &LineText, number: u64, count: u64) -> String {
    match text {
        LineText::Number => number.to_string(),
        LineText::LineCount => count.to_string(),
        LineText::Fixed(fixed) => fixed.clone(),
    }
}

pub fn input_text(text: &LineText, count: u64) -> String {
    (1..=count)
        .map(|number| format!("{}\n", line_text(text, number, count)))
        .collect()
}

pub fn check_output(
    check: &Check,
    text: &LineText,
    lines: u64,
    stdout: &str,
) -> Result<(), String> {
    let expected = check.expected(lines).map_err(|e| e.to_string())?;
    let printed: Vec<&str> = stdout.lines().collect();
    let last = printed.iter().rposition(|line| !line.trim().is_empty());
    let Some(last) = last else {
        return Err(format!(
            "for {lines} lines it printed nothing, not {expected}"
        ));
    };
    if *check == Check::EchoedThenSum {
        check_echoes(text, lines, &printed[..last])?;
    }
    let value = printed[last].trim();
    if value.parse::<i64>() == Ok(expected) {
        Ok(())
    } else {
        Err(format!(
            "for {lines} lines it printed {value}, not {expected}"
        ))
    }
}

fn check_echoes(text: &LineText, lines: u64, echoed: &[&str]) -> Result<(), String> {
    if echoed.len() as u64 != lines {
        return Err(format!(
            "for {lines} lines it printed {} echoed lines, not {lines}",
            echoed.len()
        ));
    }
    for (number, line) in (1..=lines).zip(echoed) {
        let wanted = line_text(text, number, lines);
        if *line != wanted {
            return Err(format!(
                "for {lines} lines its echoed line {number} is {line}, not {wanted}"
            ));
        }
    }
    Ok(())
}
