use std::io::{self, BufRead};
use std::process::{self, ExitCode};

fn parse_int(text: &str) -> Option<i64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn fib(n: i64) -> i64 {
    if n < 2 {
        return n;
    }
    let Some(sum) = fib(n - 1).checked_add(fib(n - 2)) else {
        process::exit(1);
    };
    sum
}

fn main() -> ExitCode {
    let mut sum: i64 = 0;
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else {
            return ExitCode::FAILURE;
        };
        let Some(n) = parse_int(&line) else {
            println!("-1");
            return ExitCode::SUCCESS;
        };
        let Some(next) = sum.checked_add(fib(n)) else {
            return ExitCode::FAILURE;
        };
        sum = next;
    }
    println!("{sum}");
    ExitCode::SUCCESS
}
