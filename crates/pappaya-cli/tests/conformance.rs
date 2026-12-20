mod command;
mod common;
mod programs;
mod root;

use std::fs;
use std::ops::Range;
use std::path::PathBuf;
use std::process::Command;

use pappaya_cli::conformance::{
    Expectation, RowLayout, TableLayout, Workspace, code_table_layout, code_table_mismatches,
    halted, parse_expectation, run_case, run_suite,
};
use pappaya_interp::Halt;

use common::Scratch;
use pappaya_diag::Code;
use root::repo_root;

fn spec() -> PathBuf {
    repo_root().join("spec/pappaya-v0.md")
}

#[test]
fn header_parse() {
    let cases = [
        (
            "rule: R7\nexpect: error E0105\n",
            "R7",
            Expectation::Error(Code::UncoveredCase),
        ),
        (
            "rule: R4\nexpect: fix E0200\n",
            "R4",
            Expectation::Fix(Code::ImmutableAssignment),
        ),
        (
            "rule: R15\nexpect: abort R0003\n",
            "R15",
            Expectation::Abort(Code::DivisionByZero),
        ),
        (
            "rule: R17\nexpect: value [\"a b\", 1]\n",
            "R17",
            Expectation::Value("[\"a b\", 1]".into()),
        ),
    ];
    for (text, rule, expect) in cases {
        let header = parse_expectation(text).expect("valid header");
        assert_eq!(header.rule, rule);
        assert_eq!(header.expect, expect);
    }
    assert!(parse_expectation("expect: error E0105\n").is_err());
    assert!(parse_expectation("rule: R7\n").is_err());
    assert!(parse_expectation("rule: R7\nexpect: guess E0105\n").is_err());
    assert!(parse_expectation("rule: R7\nexpect: error\n").is_err());
}

#[test]
fn missing_header_is_a_failure() {
    let scratch = Scratch::new();
    scratch.file("lonely.papx", "function main() {}");
    scratch.file("orphan.expect", "rule: R17\nexpect: value ()\n");
    let report = run_suite(scratch.dir(), &spec());
    let failed: Vec<String> = report
        .failed
        .iter()
        .map(|(path, _)| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(failed, ["lonely.papx", "orphan.expect"]);
}

#[test]
fn wrong_expectation_is_a_failure() {
    let scratch = Scratch::new();
    scratch.file("value.papx", "function main() -> Int { return 1; }");
    scratch.file("value.expect", "rule: R17\nexpect: value 2\n");
    scratch.file(
        "extra.papx",
        "function main() { let a: Int = \"x\"; let b = c; }",
    );
    scratch.file("extra.expect", "rule: R1\nexpect: error E0100\n");
    let report = run_suite(scratch.dir(), &spec());
    assert_eq!(report.passed.len(), 0);
    assert_eq!(report.failed.len(), 2, "{:?}", report.failed);
    assert!(
        report
            .failed
            .iter()
            .any(|(_, reason)| reason.contains("E0101")),
        "{:?}",
        report.failed
    );
}

#[test]
fn unknown_rule_is_reported() {
    let scratch = Scratch::new();
    scratch.file("odd.papx", "function main() {}");
    scratch.file("odd.expect", "rule: R99\nexpect: value ()\n");
    let report = run_suite(scratch.dir(), &spec());
    assert_eq!(report.unknown_rules.len(), 1);
    assert_eq!(report.unknown_rules[0].1, "R99");
    assert!(report.untested_rules.contains(&"R1".to_string()));
    assert!(report.untested_codes.contains(&"E0100".to_string()));
    assert!(!report.is_clean());
}

#[test]
fn suite_is_complete() {
    let report = run_suite(&repo_root().join("conformance"), &spec());
    assert_eq!(report.failed, []);
    assert_eq!(report.unknown_rules, []);
    assert_eq!(report.untested_rules, Vec::<String>::new());
    assert_eq!(report.untested_codes, Vec::<String>::new());
    assert!(
        report.passed.len() >= 60,
        "only {} tests",
        report.passed.len()
    );
    assert!(report.is_clean());
}

const RULES_WITH_RUN_TIME_MEANING: [&str; 10] = [
    "R1", "R2", "R5", "R7", "R8", "R10", "R15", "R17", "R18", "R19",
];

#[test]
fn every_rule_with_run_time_meaning_has_a_test_that_runs_to_the_end() {
    let expectations: Vec<_> = programs::programs_in("conformance", "expect")
        .iter()
        .map(|path| {
            let text = fs::read_to_string(path).expect("expect file");
            parse_expectation(&text).expect("valid expect file")
        })
        .collect();
    let with_value_tests: Vec<&str> = RULES_WITH_RUN_TIME_MEANING
        .into_iter()
        .filter(|rule| {
            expectations.iter().any(|header| {
                header.rule == *rule
                    && matches!(header.expect, Expectation::Value(_) | Expectation::Exit(_))
            })
        })
        .collect();
    assert_eq!(with_value_tests, RULES_WITH_RUN_TIME_MEANING);
}

#[test]
fn conformance_command_reports_and_sets_exit_status() {
    let out = command::pappaya()
        .current_dir(repo_root())
        .args(["conformance", "conformance"])
        .output()
        .expect("pappaya runs");
    let stdout = common::text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("FAIL 0"), "{stdout}");
    assert!(stdout.contains("UNTESTED: none"), "{stdout}");

    let scratch = Scratch::new();
    scratch.file("value.papx", "function main() -> Int { return 1; }");
    scratch.file("value.expect", "rule: R17\nexpect: value 2\n");
    let spec_path = spec();
    let out = command::pappaya()
        .args([
            "conformance",
            scratch.dir().to_str().unwrap(),
            "--spec",
            spec_path.to_str().unwrap(),
        ])
        .output()
        .expect("pappaya runs");
    let stdout = common::text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(stdout.contains("FAIL 1"), "{stdout}");
}

fn one_case(source: &str, expect: &str) -> Vec<(PathBuf, String)> {
    let scratch = Scratch::new();
    scratch.file("case.papx", source);
    scratch.file("case.expect", expect);
    run_suite(scratch.dir(), &spec()).failed
}

#[test]
fn header_lines_are_strict() {
    let header = parse_expectation("rule: R4\nexpect: error E0200\nat: 3:5\n").expect("valid");
    assert_eq!(header.at, Some((3, 5)));
    for bad in [
        "rule: R4\nrule: R5\nexpect: error E0200\n",
        "rule: R4\nexpect: error E0200\nexpect: error E0201\n",
        "rule: R4\nexpect: error E0200\nat: 3:5\nat: 3:6\n",
        "rule: R17\nexpect: value \n",
        "rule: R4\nexpect: error E0200\nat: 3\n",
        "rule: R4\nexpect: error E9999\n",
    ] {
        assert!(parse_expectation(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn an_error_test_needs_exactly_one_diagnostic_at_the_stated_place() {
    let two = "function main() { let a: Int = \"x\"; let b: Int = \"y\"; }";
    assert_eq!(one_case(two, "rule: R1\nexpect: error E0100\n").len(), 1);
    let one = "function main() {\n    let a: Int = \"x\";\n}";
    assert_eq!(
        one_case(one, "rule: R1\nexpect: error E0100\nat: 2:18\n").len(),
        0
    );
    assert_eq!(
        one_case(one, "rule: R1\nexpect: error E0100\nat: 2:5\n").len(),
        1
    );
}

#[test]
fn a_fix_test_applies_the_fix_and_rechecks() {
    let source = "function main() {\n    let é = 1;\n    é = 2;\n}";
    let fixed = pappaya_cli::conformance::apply_fix(
        source,
        &pappaya_diag::Fix {
            message: String::new(),
            edits: vec![pappaya_diag::Edit {
                span: pappaya_diag::Span {
                    line: 2,
                    col: 5,
                    end_line: 2,
                    end_col: 8,
                    origin: 0,
                    node: 0,
                    sentence: None,
                },
                replacement: "var".into(),
            }],
        },
    );
    assert_eq!(
        fixed,
        Ok("function main() {\n    var é = 1;\n    é = 2;\n}".to_string())
    );
    let ascii = "function main() {\n    let x = 1;\n    x = 2;\n}";
    assert_eq!(one_case(ascii, "rule: R4\nexpect: fix E0200\n").len(), 0);
}

#[test]
fn a_test_cites_the_rule_that_names_its_code() {
    let source = "function main() { let a = b; }";
    assert_eq!(one_case(source, "rule: R3\nexpect: error E0101\n").len(), 0);
    assert_eq!(one_case(source, "rule: R1\nexpect: error E0101\n").len(), 1);
    let unit = "function main() -> Int { return; }";
    assert_eq!(one_case(unit, "rule: R9\nexpect: error E0100\n").len(), 0);
}

#[test]
fn a_bare_and_a_qualified_citation_of_one_rule_are_judged_alike() {
    let reassigned = "function f(x: Int) {\n    x = 2;\n}\n\nfunction main() {}\n";
    let fixed = "function main() -> Int {\n    let total = 0;\n    total = total + 1;\n    return total;\n}\n";
    for (source, expect) in [
        (reassigned, "expect: error E0200\n"),
        (fixed, "expect: fix E0200\n"),
    ] {
        let rule = if expect.starts_with("expect: fix") {
            "R16"
        } else {
            "R4"
        };
        for cited in [rule.to_string(), format!("core:{rule}")] {
            let scratch = Scratch::new();
            scratch.file("case.papx", source);
            scratch.file("case.expect", &format!("rule: {cited}\n{expect}"));
            let report = run_suite(scratch.dir(), &spec());
            assert_eq!(report.failed, [], "{cited}: {expect}");
            assert_eq!(report.unknown_rules, [], "{cited}: {expect}");
            assert_eq!(report.passed.len(), 1, "{cited}: {expect}");
            assert!(
                !report.untested_rules.contains(&rule.to_string()),
                "{cited}: {expect}"
            );
        }
    }
}

const P0009_ROW: &str = "| P0009 | S1 | Pappaya has no comments |";
const P0009_MISSING: &str =
    "P0009 S1 \"Pappaya has no comments\" is in the checker but not in the spec";

fn splice(text: &str, range: Range<usize>, with: &str) -> String {
    format!("{}{with}{}", &text[..range.start], &text[range.end..])
}

fn line_span(text: &str, range: &Range<usize>) -> Range<usize> {
    range.start..range.start + text[range.clone()].trim_end().len()
}

fn layout(spec_text: &str) -> TableLayout {
    code_table_layout(spec_text).expect("the runner finds the code table")
}

fn code_row(spec_text: &str, wanted: &str) -> RowLayout {
    layout(spec_text)
        .rows
        .into_iter()
        .find(|row| {
            row.decoded
                .as_ref()
                .is_some_and(|(code, _, _)| code == wanted)
        })
        .unwrap_or_else(|| panic!("the {wanted} row"))
}

fn row_of(spec_text: &str, wanted: &str) -> Range<usize> {
    code_row(spec_text, wanted).line
}

fn cell_of(spec_text: &str, wanted: &str, column: usize) -> Range<usize> {
    let cell = code_row(spec_text, wanted).cells[column].clone();
    let written = &spec_text[cell.clone()];
    let start = cell.start + written.len() - written.trim_start().len();
    start..start + written.trim().len()
}

fn table_lines(spec_text: &str) -> (Range<usize>, Range<usize>) {
    let table = layout(spec_text);
    (table.header, table.delimiter)
}

fn heading_of(spec_text: &str) -> Range<usize> {
    line_span(spec_text, &layout(spec_text).heading)
}

fn spellings() -> Vec<(&'static str, String)> {
    let live = fs::read_to_string(spec()).expect("spec");
    let setext = splice(
        &live,
        heading_of(&live),
        "Diagnostic codes\n----------------",
    );
    let compact = splice(
        &live,
        row_of(&live, "P0009"),
        "|P0009|S1|Pappaya has no comments|",
    );
    let padded = splice(
        &live,
        row_of(&live, "P0009"),
        "|   ` P0009 `   |   `S1`  | Pappaya has no comments |",
    );
    vec![
        ("live", live),
        ("setext", setext),
        ("compact", compact),
        ("padded", padded),
    ]
}

#[test]
fn the_spec_code_table_must_match_the_checker() {
    for (spelling, spec_text) in spellings() {
        let before = row_of(&spec_text, "R0004").start;
        let extra = splice(&spec_text, before..before, "| E0999 | R1 | invented |\n");
        let scratch = Scratch::new();
        let spec_path = scratch.file("spec.md", &extra);
        let report = run_suite(&repo_root().join("conformance"), &spec_path);
        assert!(!report.is_clean());
        assert_eq!(
            report.code_table,
            ["E0999 R1 \"invented\" is in the spec but not in the checker"],
            "{spelling}"
        );
    }
}

#[test]
fn a_code_table_row_must_match_whole_and_once() {
    for (spelling, spec_text) in spellings() {
        let row = row_of(&spec_text, "P0009");
        let missing = [P0009_MISSING];
        assert_eq!(code_table_mismatches(&spec_text), [] as [String; 0]);
        let retitled = splice(
            &spec_text,
            row.clone(),
            "| P0009 | S1 | Comments are allowed |",
        );
        assert_eq!(
            code_table_mismatches(&retitled),
            [
                "P0009 S1 \"Comments are allowed\" is in the spec but not in the checker",
                P0009_MISSING,
            ],
            "{spelling}"
        );
        let twice = splice(
            &spec_text,
            row.clone(),
            &format!("{P0009_ROW}\n{P0009_ROW}"),
        );
        assert_eq!(
            code_table_mismatches(&twice),
            ["P0009 has 2 rows in the spec"],
            "{spelling}"
        );
        let deleted = splice(&spec_text, row.start..row.end + 1, "");
        assert_eq!(code_table_mismatches(&deleted), missing, "{spelling}");
        let elsewhere = [
            ("fenced", format!("{deleted}\n```\n{P0009_ROW}\n```\n")),
            ("before", format!("{P0009_ROW}\n{deleted}")),
            (
                "after",
                format!(
                    "{deleted}\n## Later\n\n| Code | Rule | Meaning |\n| --- | --- | --- |\n{P0009_ROW}\n"
                ),
            ),
            ("indented", format!("{deleted}\n    {P0009_ROW}\n")),
            (
                "long-fence",
                format!("{deleted}\n````\n{P0009_ROW}\n````\n"),
            ),
            (
                "tilde-fence",
                format!("{deleted}\n~~~~\n```\n{P0009_ROW}\n~~~~\n"),
            ),
        ];
        for (case, text) in elsewhere {
            assert_eq!(code_table_mismatches(&text), missing, "{spelling} {case}");
        }
        let unpiped = splice(&spec_text, row.end..row.end, "\nP0999 | S1 | invented");
        assert_eq!(
            code_table_mismatches(&unpiped),
            ["\"P0999 | S1 | invented\" in the code table is not a row of code, rule and meaning"],
            "{spelling}"
        );
        for (case, lead) in [("one-space", " "), ("four-spaces", "    "), ("tab", "\t")] {
            let indented = splice(&spec_text, row.start..row.start, lead);
            let written = &indented[row.start..row.end + lead.len()];
            assert_eq!(
                code_table_mismatches(&indented),
                [
                    format!(
                        "\"{written}\" in the code table is not a row of code, rule and meaning"
                    ),
                    P0009_MISSING.to_string(),
                ],
                "{spelling} {case}"
            );
            let (header, delimiter) = table_lines(&spec_text);
            for (line, edge) in [("header", header), ("delimiter", delimiter)] {
                let moved = splice(&spec_text, edge.start..edge.start, lead);
                let report = code_table_mismatches(&moved);
                assert!(!report.is_empty(), "{spelling} {case} {line}");
                assert!(
                    report[1..]
                        .iter()
                        .all(|line| line.ends_with("is in the checker but not in the spec")),
                    "{spelling} {case} {line}: {report:?}"
                );
                assert_eq!(
                    report.len(),
                    1 + Code::ALL.len(),
                    "{spelling} {case} {line}"
                );
            }
        }
        let malformed = splice(&spec_text, row.end..row.end, "\n| P09 | S1 |\n| | | |");
        assert_eq!(
            code_table_mismatches(&malformed),
            [
                "\"| P09 | S1 |\" in the code table is not a row of code, rule and meaning",
                "\"| | | |\" in the code table is not a row of code, rule and meaning",
            ],
            "{spelling}"
        );
    }
}

fn conformance_with_spec(spec_text: &str, name: &str) -> (Option<i32>, Vec<String>) {
    let scratch = Scratch::new();
    let spec_path = scratch.file("spec.md", spec_text);
    let out = command::pappaya()
        .current_dir(repo_root())
        .args(["conformance", "conformance", "--spec"])
        .arg(&spec_path)
        .output()
        .unwrap_or_else(|err| panic!("{name}: {err}"));
    let lines = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix("CODE TABLE: "))
        .map(String::from)
        .collect();
    (out.status.code(), lines)
}

fn refused_row(spec_text: &str, spelled: &str, name: &str) {
    let row = row_of(spec_text, "P0009");
    let edited = splice(spec_text, cell_of(spec_text, "P0009", 0), spelled);
    let edited_row = edited[row.start..]
        .lines()
        .next()
        .expect("the edited row")
        .trim_end()
        .to_string();
    assert!(edited_row.contains(spelled), "{name}");
    let (status, lines) = conformance_with_spec(&edited, name);
    assert_eq!(status, Some(1), "{name}");
    assert_eq!(
        lines,
        [
            format!("\"{edited_row}\" in the code table is not a row of code, rule and meaning"),
            P0009_MISSING.to_string(),
        ],
        "{name}"
    );
}

#[test]
fn the_code_table_must_sit_under_an_h2_and_no_cell_may_hold_markup_other_than_text() {
    for (spelling, spec_text) in spellings() {
        let name = |case: &str| format!("cli-table-{case}-{spelling}");
        assert_eq!(
            conformance_with_spec(&spec_text, &name("clean")),
            (Some(0), Vec::new()),
            "{spelling}"
        );
        let heading = heading_of(&spec_text);
        for (case, written) in [
            ("h1", "# Diagnostic codes"),
            ("split", "## Diagnos<br>tic codes"),
            ("emphasis", "## *Diagnostic* codes"),
            ("code", "## `Diagnostic codes`"),
        ] {
            let (status, lines) =
                conformance_with_spec(&splice(&spec_text, heading.clone(), written), &name(case));
            assert_eq!(status, Some(1), "{spelling} {case}");
            assert_eq!(
                lines[0], "there is no table of Code, Rule, Meaning under `## Diagnostic codes`",
                "{spelling} {case}"
            );
            assert_eq!(lines.len(), 1 + Code::ALL.len(), "{spelling} {case}");
        }
        for (case, spelled) in [
            ("br", "P00<br>09"),
            ("html", "<b>P0009</b>"),
            ("image", "![P0009](../brand/Pappaya-Icon-Proof.png)"),
            ("link", "[P0009](x.md)"),
            ("strong", "**P0009**"),
            ("two-spans", "`P00` `09`"),
        ] {
            refused_row(&spec_text, spelled, &name(case));
        }
        for (case, column, spelled) in [("code-span", 0, "`P0009`"), ("rule-span", 1, "`S1`")] {
            let as_code = splice(&spec_text, cell_of(&spec_text, "P0009", column), spelled);
            assert_eq!(
                conformance_with_spec(&as_code, &name(case)),
                (Some(0), Vec::new()),
                "{spelling} {case}"
            );
        }
    }
}

#[test]
fn a_code_section_without_a_rendered_table_is_reported() {
    for (spelling, plain) in spellings() {
        let (header, delimiter) = table_lines(&plain);
        let example = format!(
            "```\n{}\n{}\n```\n\n",
            &plain[header.clone()],
            &plain[delimiter]
        );
        let decoy =
            format!("## *Diagnostic codes*\n\n| Example |\n| --- |\n| Placeholder |\n\n{plain}");
        for (context, spec_text) in [
            ("plain", plain.clone()),
            ("example", example + &plain),
            ("decoy", decoy),
        ] {
            assert_eq!(
                code_row(&spec_text, "P0009").decoded,
                Some((
                    "P0009".into(),
                    "S1".into(),
                    "Pappaya has no comments".into()
                )),
                "{spelling} {context}"
            );
            let (header, delimiter) = table_lines(&spec_text);
            let no_delimiter = splice(&spec_text, header.end..delimiter.end, "");
            assert_whole_table_refused(
                &no_delimiter,
                &format!("table-no-delimiter-{spelling}-{context}"),
                "there is no table of Code, Rule, Meaning under `## Diagnostic codes`",
            );
            let renamed = splice(&spec_text, header, "| Code | Rule | Title |");
            assert_whole_table_refused(
                &renamed,
                &format!("table-renamed-{spelling}-{context}"),
                "the table under `## Diagnostic codes` has the columns Code, Rule, Title, not Code, Rule, Meaning",
            );
        }
    }
}

fn assert_whole_table_refused(spec_text: &str, name: &str, first: &str) {
    let report = code_table_mismatches(spec_text);
    assert_eq!(report.first().map(String::as_str), Some(first), "{name}");
    assert_eq!(report.len(), 1 + Code::ALL.len(), "{name}");
    assert!(
        report[1..]
            .iter()
            .all(|line| line.ends_with("is in the checker but not in the spec")),
        "{name}"
    );
}

#[test]
fn hostile_specs_get_a_report_and_never_a_panic() {
    let live = fs::read_to_string(spec()).expect("spec");
    let row = row_of(&live, "P0009");
    let (header, delimiter) = table_lines(&live);
    let heading = heading_of(&live);
    let places = [
        heading.start,
        header.start,
        delimiter.start,
        row.start,
        row.end,
        0,
    ];
    let pieces = [
        "    ",
        "\t",
        "> ",
        "- ",
        "1. ",
        "\u{a0}",
        "|",
        "\\|",
        "`",
        "```\n",
        "<br>",
        "*",
        "]",
        "## *Diagnostic codes*\n\n| Example |\n| --- |\n| Placeholder |\n\n",
        "Diagnostic codes\n---\n",
        "| Code | Rule |\n| --- | --- |\n",
        "\n",
        "",
    ];
    let mut checked = 0;
    for at in places {
        for piece in pieces {
            let hostile = splice(&live, at..at, piece);
            let outcome = std::panic::catch_unwind(|| code_table_mismatches(&hostile));
            assert!(outcome.is_ok(), "a panic at {at} with {piece:?}");
            checked += 1;
        }
    }
    assert!(checked > 0, "no spec mutations ran");
    assert_eq!(checked, places.len() * pieces.len());
    for lead in ["    ", "\t", "> ", "\u{a0}"] {
        let hostile = splice(&live, row.start..row.start, lead);
        assert_ne!(
            code_table_mismatches(&hostile),
            [] as [String; 0],
            "{lead:?} before the P0009 row"
        );
    }
}

#[test]
fn a_nonbreaking_space_after_the_header_is_a_cli_error() {
    let live = fs::read_to_string(spec()).expect("spec");
    let (header, _) = table_lines(&live);
    for ending in [
        "| Code | Rule | Meaning\u{a0}",
        "| Code | Rule | Meaning |\u{a0}",
    ] {
        let hostile = splice(&live, header.clone(), ending);
        let (status, problems) = conformance_with_spec(&hostile, "nonbreaking space after header");
        assert_eq!(status, Some(1), "{ending:?}: {problems:?}");
        assert!(!problems.is_empty(), "{ending:?}");
    }
}

#[test]
fn the_delimiter_still_needs_its_pipe_after_header_whitespace() {
    let live = fs::read_to_string(spec()).expect("spec");
    let (header, delimiter) = table_lines(&live);
    for ending in [" ", "\t", "\r"] {
        let clean = splice(&live, header.end..header.end, ending);
        assert!(code_table_mismatches(&clean).is_empty(), "{ending:?}");
        let broken = splice(
            &live,
            header.end..delimiter.start + 1,
            &format!("{ending}\n"),
        );
        assert_whole_table_refused(
            &broken,
            ending,
            "the table under `## Diagnostic codes` must start its header and delimiter lines with `|`",
        );
    }
}

#[test]
fn an_exit_test_sets_up_the_run_and_checks_both_streams() {
    let header = parse_expectation(
        "rule: R19\nstdin: a\\tb\\r\\n\nargs: x  -y\nclosed: stderr\nexpect: exit 1\nstdout: \\\"q\\\"\\\\\n",
    )
    .expect("valid header");
    assert_eq!(header.expect, Expectation::Exit(1));
    assert_eq!(header.setup.stdin, "a\tb\r\n");
    assert_eq!(header.setup.args, ["x", "-y"]);
    assert_eq!(header.setup.closed, Some(pappaya_interp::Stream::Stderr));
    assert_eq!(header.stdout, "\"q\"\\");
    assert_eq!(header.stderr, "");
    let bare =
        parse_expectation("rule: R19\nexpect: exit 0\nstdout:\nstdin:\n").expect("bare keys");
    assert_eq!((bare.stdout.as_str(), bare.setup.stdin.as_str()), ("", ""));
    for bad in [
        "rule: R19\nexpect: value 1\nstdout: 1\n",
        "rule: R19\nexpect: exit 1\nstdin: \\x\n",
        "rule: R19\nexpect: exit 300\n",
        "rule: R19\nexpect: exit 0\nclosed: stdin\n",
        "rule: R19\nexpect: exit 0\nargs: a\nargs: b\n",
        "rule: R18\nexpect: error E0122\nstdin: x\n",
        "rule: R18\nexpect: fix E0202\nclosed: stdout\n",
    ] {
        assert!(parse_expectation(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn an_exit_test_fails_on_a_wrong_status_or_stream() {
    let program = "function main(out: Stdout) -> Result[Unit, String] {\n    print(out, \"hi\");\n    return Err(\"no\");\n}\n";
    let run = |expect: &str| run_case(program, &parse_expectation(expect).expect("valid header"));
    assert_eq!(
        run("rule: R19\nexpect: exit 1\nstdout: hi\\n\nstderr: error: no\\n\n"),
        Ok(())
    );
    assert!(run("rule: R19\nexpect: exit 0\nstdout: hi\\n\nstderr: error: no\\n\n").is_err());
    assert!(run("rule: R19\nexpect: exit 1\nstderr: error: no\\n\n").is_err());
    assert!(run("rule: R19\nexpect: exit 1\nstdout: hi\\n\n").is_err());
}

#[test]
fn an_abort_test_may_check_what_was_written_first() {
    let program = "function main(out: Stdout) -> Int {\n    print(out, \"before\");\n    let zero = 0;\n    return 1 / zero;\n}\n";
    let run = |expect: &str| run_case(program, &parse_expectation(expect).expect("valid header"));
    assert_eq!(
        run("rule: R15\nexpect: abort R0003\nstdout: before\\n\n"),
        Ok(())
    );
    assert!(run("rule: R15\nexpect: abort R0003\n").is_err());
    assert!(run("rule: R15\nexpect: abort R0003\nstdout: after\\n\n").is_err());
    assert!(run("rule: R15\nexpect: abort R0003\nstdout: before\\n\nstderr: x\n").is_err());
}

#[test]
fn a_workspace_never_takes_over_a_folder_it_did_not_make() {
    let scratch = Scratch::new();
    let taken = scratch
        .dir()
        .join(format!("pappaya-conformance-{}-0", std::process::id()));
    fs::create_dir(&taken).expect("made");
    fs::write(taken.join("keep.txt"), "mine").expect("written");
    let workspace = Workspace::create_in(scratch.dir()).expect("a workspace");
    let made = workspace.folder().to_path_buf();
    assert_ne!(made, taken);
    drop(workspace);
    assert!(!made.exists());
    assert_eq!(
        fs::read_to_string(taken.join("keep.txt")).expect("kept"),
        "mine"
    );
}

#[test]
fn only_a_program_that_asks_for_files_needs_a_temporary_folder() {
    let scratch = Scratch::new();
    scratch.file("value.papx", "function main() -> Int { return 1; }");
    scratch.file("value.expect", "rule: R17\nexpect: value 1\n");
    scratch.file(
        "files.papx",
        "function main(fs: Fs) -> Result[String, IoError] { return read_file(fs, \"x\"); }",
    );
    scratch.file(
        "files.expect",
        "rule: R18\nexpect: value Err(IoError.NotFound(\"x\"))\n",
    );
    let spec_path = spec();
    let out = command::pappaya()
        .args([
            "conformance",
            scratch.dir().to_str().unwrap(),
            "--spec",
            spec_path.to_str().unwrap(),
        ])
        .env("TMPDIR", scratch.dir().join("missing"))
        .output()
        .expect("pappaya runs");
    let stdout = common::text(&out.stdout);
    assert!(stdout.contains("PASS 1\nFAIL 1\n"), "{stdout}");
    assert!(stdout.contains("files.papx: cannot make"), "{stdout}");
}

#[test]
fn a_test_may_be_marked_unix_only() {
    let header = parse_expectation("rule: R18\nexpect: value 1\nplatform: unix\n").expect("valid");
    assert!(header.setup.unix_only);
    for bad in [
        "rule: R18\nexpect: value 1\nplatform: windows\n",
        "rule: R18\nexpect: error E0122\nplatform: unix\n",
    ] {
        assert!(parse_expectation(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_relative_or_empty_temporary_folder_still_gives_a_workspace() {
    for temporary in ["", "."] {
        let scratch = Scratch::new();
        let suite = scratch.dir().join("suite");
        fs::create_dir(&suite).expect("made");
        fs::write(
            suite.join("files.papx"),
            "function main(fs: Fs) -> Result[String, IoError] {\n    write_file(fs, \"a.txt\", \"kept\")?;\n    return read_file(fs, \"a.txt\");\n}\n",
        )
        .expect("written");
        fs::write(
            suite.join("files.expect"),
            "rule: R18\nexpect: value Ok(\"kept\")\n",
        )
        .expect("written");
        let spec_path = spec();
        let out = command::pappaya()
            .args([
                "conformance",
                "suite",
                "--spec",
                spec_path.to_str().unwrap(),
            ])
            .current_dir(scratch.dir())
            .env("TMPDIR", temporary)
            .output()
            .expect("pappaya runs");
        let stdout = common::text(&out.stdout);
        assert!(
            stdout.contains("PASS 1\nFAIL 0\n"),
            "{temporary:?}: {stdout}"
        );
        let left: Vec<_> = fs::read_dir(scratch.dir())
            .expect("listed")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(left, ["suite"], "{temporary:?}");
    }
}

#[cfg(unix)]
fn relative_from(base: &std::path::Path, target: &std::path::Path) -> PathBuf {
    let shared = base
        .components()
        .zip(target.components())
        .take_while(|(a, b)| a == b)
        .count();
    let mut relative: PathBuf = (shared..base.components().count()).map(|_| "..").collect();
    relative.extend(target.components().skip(shared));
    relative
}

#[cfg(unix)]
#[test]
fn a_workspace_made_from_a_relative_parent_keeps_an_absolute_path() {
    let scratch = Scratch::new();
    let here = std::env::current_dir().expect("a working directory");
    let parent = relative_from(&here, scratch.dir());
    assert!(parent.is_relative(), "{}", parent.display());
    let workspace = Workspace::create_in(&parent).expect("a workspace");
    let folder = workspace.folder().to_path_buf();
    assert!(folder.is_absolute(), "{}", folder.display());
    let real = |path: &std::path::Path| fs::canonicalize(path).expect("exists");
    assert_eq!(
        real(folder.parent().expect("a parent")),
        real(scratch.dir())
    );
    drop(workspace);
    assert!(
        !scratch
            .dir()
            .join(folder.file_name().expect("a name"))
            .exists()
    );
}

#[cfg(unix)]
#[test]
fn a_workspace_that_cannot_be_placed_names_the_path_it_tried() {
    let scratch = Scratch::new();
    let suite = scratch.dir().join("suite");
    fs::create_dir(&suite).expect("made");
    fs::write(
        suite.join("files.papx"),
        "function main(fs: Fs) -> Result[String, IoError] {\n    return read_file(fs, \"a.txt\");\n}\n",
    )
    .expect("written");
    fs::write(
        suite.join("files.expect"),
        "rule: R18\nexpect: value Err(IoError.NotFound(\"a.txt\"))\n",
    )
    .expect("written");
    let spec_path = spec();
    let child = command::colourless(Command::new("sh"))
        .arg("-c")
        .arg("mkdir ./gone && cd ./gone && rmdir ../gone && exec \"$0\" conformance \"$1\" --spec \"$2\"")
        .arg(env!("CARGO_BIN_EXE_pappaya"))
        .arg(&suite)
        .arg(&spec_path)
        .current_dir(scratch.dir())
        .env("TMPDIR", "relative/parent")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("sh runs pappaya");
    let pid = child.id();
    let out = child.wait_with_output().expect("pappaya finishes");
    let stdout = common::text(&out.stdout);
    assert!(
        stdout.contains(&format!(
            "cannot find relative/parent/pappaya-conformance-{pid}-0: "
        )),
        "stdout: {stdout}\nstderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn a_malformed_halt_fails_a_case_as_refused_as_malformed() {
    let problem =
        "this program was not proven by the checker: a value should be a Bool, but it is 7";
    assert_eq!(
        halted(&Halt::Malformed(problem.to_string())),
        format!("refused as malformed: {problem}")
    );
}
