use pappaya_check::resolved::Program;
use pappaya_diag::Span;

pub fn every_span_of(program: &Program) -> Vec<Span> {
    let mut found = Vec::new();
    let _ = program.clone().respanned(|span| {
        found.push(span);
        span
    });
    found
}
