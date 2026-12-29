use std::io::{self, BufRead, BufWriter, Write};

fn parse_int(text: &str) -> Option<i64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn main() -> io::Result<()> {
    let mut out = BufWriter::new(io::stdout().lock());
    let mut sum = 0_i64;
    for line in io::stdin().lock().lines() {
        let line = line?;
        writeln!(out, "{line}")?;
        let Some(number) = parse_int(&line) else {
            writeln!(out, "-1")?;
            return out.flush();
        };
        sum = sum
            .checked_add(number)
            .ok_or_else(|| io::Error::other("sum overflow"))?;
        out.flush()?;
    }
    writeln!(out, "{sum}")?;
    out.flush()
}
