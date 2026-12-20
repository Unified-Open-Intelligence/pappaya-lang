use std::io::{self, BufRead};
use std::process::ExitCode;

fn parse_int(text: &str) -> Option<i64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn read_numbers() -> io::Result<Vec<i64>> {
    let mut numbers = Vec::new();
    for line in io::stdin().lock().lines() {
        numbers.push(parse_int(&line?).unwrap_or(0));
    }
    Ok(numbers)
}

fn main() -> ExitCode {
    let Ok(numbers) = read_numbers() else {
        return ExitCode::FAILURE;
    };
    let mut sum: i64 = 0;
    for _ in 0..1000 {
        let mut index = 0;
        while index < numbers.len() {
            let Some(next) = sum.checked_add(numbers[index]) else {
                return ExitCode::FAILURE;
            };
            sum = next;
            index += 1;
        }
    }
    println!("{sum}");
    ExitCode::SUCCESS
}
