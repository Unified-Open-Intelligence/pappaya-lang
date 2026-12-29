use std::io::{self, BufWriter, Write};

fn main() -> io::Result<()> {
    let mut out = BufWriter::new(io::stdout().lock());
    for current in 1_i64..=1_000_000 {
        writeln!(out, "{current}")?;
    }
    out.flush()
}
