use pappaya_cli::commands::{Diagnosis, diagnose};
use pappaya_diag::Code;

fn codes(diagnosis: &Diagnosis) -> Vec<Code> {
    diagnosis.diagnostics().iter().map(|d| d.code).collect()
}

#[test]
fn a_syntax_error_leaves_the_source_unparsed() {
    let diagnosis = diagnose("function main( {");
    assert!(matches!(diagnosis, Diagnosis::Unparsed(_)), "{diagnosis:?}");
    assert_eq!(codes(&diagnosis), [Code::UnexpectedToken]);
}

#[test]
fn a_checker_error_rejects_the_program() {
    let diagnosis = diagnose("function main() { var y = 1; y = x; }");
    assert!(matches!(diagnosis, Diagnosis::Rejected(_)), "{diagnosis:?}");
    assert_eq!(codes(&diagnosis), [Code::UnknownName]);
}

#[test]
fn every_checker_error_is_reported() {
    let diagnosis = diagnose("function main() { let a = x; let b = y; }");
    assert_eq!(codes(&diagnosis), [Code::UnknownName, Code::UnknownName]);
}

#[test]
fn a_valid_program_is_accepted_with_nothing_to_report() {
    let diagnosis = diagnose("function main() -> Int { return 1; }");
    assert!(matches!(diagnosis, Diagnosis::Accepted(_)), "{diagnosis:?}");
    assert_eq!(codes(&diagnosis), []);
}
