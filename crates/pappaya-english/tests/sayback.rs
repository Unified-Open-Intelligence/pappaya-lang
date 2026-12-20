use std::fs;
use std::path::{Path, PathBuf};

use pappaya_english::sayback::say_back;

struct Case {
    name: String,
    source: String,
    expected: Vec<String>,
}

fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/english-conformance")
}

fn tagged<'t>(lines: &[&'t str], tag: &str) -> Vec<&'t str> {
    lines
        .iter()
        .filter_map(|line| line.strip_prefix(tag))
        .collect()
}

fn strict_source(lines: &[&str]) -> String {
    lines
        .iter()
        .filter(|line| line.starts_with("strict:"))
        .map(|line| line.strip_prefix("strict: ").unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

fn expected_lines(lines: &[&str]) -> Vec<String> {
    let unmapped = tagged(lines, "unmapped: ");
    let chosen = if unmapped.is_empty() {
        tagged(lines, "says: ")
    } else {
        unmapped
    };
    chosen.into_iter().map(String::from).collect()
}

fn accept_case(expect: &Path) -> Option<Case> {
    let text = fs::read_to_string(expect).expect("readable case");
    let lines: Vec<&str> = text.lines().collect();
    if !lines.contains(&"expect: accept") {
        return None;
    }
    let papx = expect.with_extension("papx");
    let source = if papx.exists() {
        fs::read_to_string(&papx).expect("readable strict file")
    } else {
        strict_source(&lines)
    };
    let name = expect.file_stem()?.to_string_lossy().into_owned();
    Some(Case {
        name,
        source,
        expected: expected_lines(&lines),
    })
}

fn accept_cases() -> Vec<Case> {
    let mut paths: Vec<PathBuf> = fs::read_dir(cases_dir())
        .expect("conformance folder")
        .map(|entry| entry.expect("folder entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "expect"))
        .collect();
    paths.sort();
    paths.iter().filter_map(|path| accept_case(path)).collect()
}

fn first_difference(expected: &[String], got: &[String]) -> String {
    let at = expected
        .iter()
        .zip(got)
        .position(|(want, have)| want != have)
        .unwrap_or(expected.len().min(got.len()));
    let line = |lines: &[String]| {
        lines
            .get(at)
            .map_or_else(|| "(no line)".to_string(), Clone::clone)
    };
    format!(
        "  line {}\n    want: {}\n    got:  {}",
        at + 1,
        line(expected),
        line(got)
    )
}

fn mismatch(case: &Case) -> Option<String> {
    let program = match pappaya_syntax::parse(&case.source) {
        Ok(program) => program,
        Err(error) => {
            return Some(format!(
                "{}: strict code does not parse: {error:?}",
                case.name
            ));
        }
    };
    let got = say_back(&program);
    (got != case.expected)
        .then(|| format!("{}\n{}", case.name, first_difference(&case.expected, &got)))
}

#[test]
fn every_accept_case_says_back_exactly() {
    let cases = accept_cases();
    assert!(!cases.is_empty(), "no accept cases found");
    let failures: Vec<String> = cases.iter().filter_map(mismatch).collect();
    let matched = cases.len() - failures.len();
    assert!(
        failures.is_empty(),
        "{}\n{matched} of {} accept cases say back exactly",
        failures.join("\n"),
        cases.len()
    );
}
