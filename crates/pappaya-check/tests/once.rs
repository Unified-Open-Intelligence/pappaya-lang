use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use pappaya_check::check;
use pappaya_diag::Diagnostic;
use pappaya_syntax::parse;

const ONE_OPEN_LIST: &str = "function main() -> Bool {
    let p = [];
    let q = [1];
    return [p, q] == [q, p];
}
";

const TWO_OPEN_LISTS: &str = "function main() -> Bool {
    let p = [];
    let q = [];
    return [p, q] == [q, p];
}
";

const WRONG_COUNT_UNKNOWN_ARGUMENT: &str = "function f(n: Int) -> Int {
    return n * 2;
}

function main() -> Int {
    return f(nope, 1);
}
";

fn diagnostics(src: &str) -> Vec<Diagnostic> {
    check(&parse(src).expect("test program parses"))
        .err()
        .unwrap_or_default()
}

type Position = (u32, u32);

type Report = (&'static str, Position, Position);

fn reported(src: &str) -> Vec<Report> {
    diagnostics(src)
        .iter()
        .map(|d| {
            (
                d.code.id(),
                (d.span.line, d.span.col),
                (d.span.end_line, d.span.end_col),
            )
        })
        .collect()
}

fn conformance_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance")
}

fn relative_to_conformance(path: &Path) -> String {
    path.strip_prefix(conformance_folder())
        .unwrap_or(path)
        .display()
        .to_string()
}

fn programs_under(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).expect("folder reads") {
        let item = entry.expect("folder entry reads").path();
        if item.is_dir() {
            programs_under(&item, found);
        } else if item.extension().is_some_and(|ext| ext == "papx") {
            found.push(item);
        }
    }
}

fn conformance_programs() -> Vec<(PathBuf, String)> {
    let mut paths = Vec::new();
    programs_under(&conformance_folder(), &mut paths);
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let src = fs::read_to_string(&path).expect("program reads");
            (path, src)
        })
        .collect()
}

fn repeated_reports(diagnostics: &[Diagnostic]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    diagnostics
        .iter()
        .filter(|d| {
            let span = (d.span.line, d.span.col, d.span.end_line, d.span.end_col);
            !seen.insert((d.code.id(), span))
        })
        .map(|d| format!("{} at {}:{}", d.code.id(), d.span.line, d.span.col))
        .collect()
}

#[test]
fn one_open_list_on_both_sides_of_equality_is_one_e0112() {
    assert_eq!(reported(ONE_OPEN_LIST), [("E0112", (2, 13), (2, 15))]);
}

#[test]
fn two_open_lists_are_two_e0112_one_per_binding() {
    assert_eq!(
        reported(TWO_OPEN_LISTS),
        [("E0112", (2, 13), (2, 15)), ("E0112", (3, 13), (3, 15))]
    );
}

#[test]
fn no_check_result_repeats_a_code_at_one_span() {
    let programs = conformance_programs();
    assert!(
        programs.iter().any(
            |(path, _)| path.ends_with("r3-names/one-open-list-on-both-sides-of-equality.papx")
        ),
        "the walk reaches the conformance programs"
    );
    let inline = [
        ("ONE_OPEN_LIST", ONE_OPEN_LIST),
        ("TWO_OPEN_LISTS", TWO_OPEN_LISTS),
    ];
    let mut refused_by_the_checker = 0;
    let mut repeats = Vec::new();
    let named = programs
        .iter()
        .map(|(path, src)| (relative_to_conformance(path), src.as_str()))
        .chain(inline.iter().map(|(name, src)| (name.to_string(), *src)));
    for (name, src) in named {
        let Ok(program) = parse(src) else {
            continue;
        };
        let Err(diagnostics) = check(&program) else {
            continue;
        };
        refused_by_the_checker += 1;
        for repeat in repeated_reports(&diagnostics) {
            repeats.push(format!("{name}: {repeat}"));
        }
    }
    assert!(
        refused_by_the_checker > inline.len(),
        "conformance programs the checker refuses are scanned"
    );
    assert_eq!(repeats, Vec::<String>::new());
}

#[test]
fn wrong_argument_count_still_reads_an_unknown_first_argument() {
    let found = diagnostics(WRONG_COUNT_UNKNOWN_ARGUMENT);
    let summary: Vec<(&str, u32, u32, &str)> = found
        .iter()
        .map(|d| (d.code.id(), d.span.line, d.span.col, d.message.as_str()))
        .collect();
    assert_eq!(summary.len(), 2, "{summary:?}");
    assert_eq!((summary[0].0, summary[0].1, summary[0].2), ("E0103", 6, 12));
    assert_eq!((summary[1].0, summary[1].1, summary[1].2), ("E0101", 6, 14));
    assert!(
        summary[1].3.starts_with("unknown name"),
        "{:?}",
        summary[1].3
    );
}
