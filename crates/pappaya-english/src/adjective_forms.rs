use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use pappaya_syntax::parse;

use crate::adjectives::Use;
use crate::adjectives::mutant::{Change, with_the_rule_changed};
use crate::{SourceFile, Where, canonical, check, read, say_back};

enum Read {
    Accepted(&'static str),
    Refused {
        code: &'static str,
        rule: &'static str,
        sentence: usize,
        message: Option<&'static str>,
    },
    Strict,
}

struct Form {
    row: u8,
    case: &'static str,
    read: Read,
    said: &'static [&'static str],
    output: &'static [&'static str],
}

const NOT_A_PROCEDURES_RESULT: &str = "an adjective's condition may use only it, constants, options and other adjectives, not a procedure's result";
const NOT_THE_ARGUMENTS: &str = "an adjective's condition may use only it, constants, options and other adjectives, not the arguments";

const FORMS: [Form; 10] = [
    Form {
        row: 1,
        case: "e9-adjective",
        read: Read::Accepted("function is_big(it: Int) -> Bool {"),
        said: &[
            "Each number is big when it is more than 50 (50 is not included).",
            "Let the width be 60.",
            "If the width is big, say \"big\".",
            "Otherwise, say \"small\".",
        ],
        output: &["big"],
    },
    Form {
        row: 2,
        case: "e9-adjectives-using-each-other",
        read: Read::Accepted("function is_large(it: Int) -> Bool {"),
        said: &[
            "Each number is big when it is large.",
            "Each number is large when it is big.",
            "Say 1.",
        ],
        output: &["1"],
    },
    Form {
        row: 3,
        case: "e9-adjective-using-a-procedure-result",
        read: Read::Refused {
            code: "G0005",
            rule: "E4",
            sentence: 3,
            message: Some(NOT_A_PROCEDURES_RESULT),
        },
        said: &[],
        output: &[],
    },
    Form {
        row: 3,
        case: "e12-adjective-shape-calling-a-procedure",
        read: Read::Strict,
        said: &[
            "To 'is_answer' using 'it' (number), giving number or failure of text:",
            "1. Give back the 'it'.",
            "To 'is_hot' using 'it' (number), giving true or false:",
            "1. Give back whether the outcome of 'is_answer' using the 'it' is success with 1.",
            "If the result of 'is_hot' using 1 is true, say \"hot\".",
        ],
        output: &["hot"],
    },
    Form {
        row: 4,
        case: "e9-adjective-using-the-arguments",
        read: Read::Refused {
            code: "G0005",
            rule: "E4",
            sentence: 1,
            message: Some(NOT_THE_ARGUMENTS),
        },
        said: &[],
        output: &[],
    },
    Form {
        row: 5,
        case: "e4-local-shares-an-adjective",
        read: Read::Refused {
            code: "G0006",
            rule: "E4",
            sentence: 2,
            message: None,
        },
        said: &[],
        output: &[],
    },
    Form {
        row: 5,
        case: "e13-adjective-shape-not-recognised",
        read: Read::Strict,
        said: &[
            "To 'is_big' using 'it' (number), giving true or false:",
            "1. Give back whether the 'it' is more than 50 (50 is not included).",
            "Let the big be 60.",
            "If the result of 'is_big' using the big is true, say \"big\".",
        ],
        output: &["big"],
    },
    Form {
        row: 6,
        case: "e12-adjective-with-a-taken-value",
        read: Read::Strict,
        said: &[
            "To 'is_big' using 'it' (number, taken), giving true or false:",
            "1. Give back whether the 'it' is more than 0 (0 is not included).",
            "Say \"a\".",
        ],
        output: &["a"],
    },
    Form {
        row: 7,
        case: "e10-say-a-decimal",
        read: Read::Refused {
            code: "E0100",
            rule: "R1",
            sentence: 2,
            message: None,
        },
        said: &[],
        output: &[],
    },
    Form {
        row: 7,
        case: "e10-say-as-text",
        read: Read::Accepted("    print(out_0, to_string(4));"),
        said: &["Say 4."],
        output: &["4"],
    },
];

fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/english-conformance")
}

fn case_file(form: &Form, extension: &str) -> String {
    fs::read_to_string(cases_dir().join(format!("{}.{extension}", form.case)))
        .unwrap_or_else(|_| panic!("{}: the form's case has its .{extension} file", form.case))
}

fn strict_of(form: &Form) -> String {
    case_file(form, "papx")
}

fn english_of(form: &Form) -> Vec<SourceFile> {
    vec![SourceFile {
        name: format!("{}.pap", form.case),
        text: case_file(form, "pap"),
    }]
}

fn as_one_file(lines: &[String]) -> Vec<SourceFile> {
    vec![SourceFile {
        name: "said.pap".to_string(),
        text: lines.iter().map(|line| format!("{line}\n")).collect(),
    }]
}

fn reader_failure(form: &Form) -> Option<String> {
    let case = form.case;
    match &form.read {
        Read::Accepted(line) => match check(&english_of(form)) {
            Ok(checked) => {
                let strict = checked.in_strict_code().text;
                (!strict.lines().any(|held| held == *line))
                    .then(|| format!("{case}: the strict code holds no line {line:?}:\n{strict}"))
            }
            Err(refusal) => Some(format!("{case}: refused as {}", refusal.heading())),
        },
        Read::Refused {
            code,
            rule,
            sentence,
            message,
        } => match check(&english_of(form)) {
            Ok(_) => Some(format!("{case}: accepted, not refused with {code}")),
            Err(refusal) => {
                let number = match &refusal.at {
                    Where::Sentence(place) => Some(place.number),
                    Where::Heading { .. } => None,
                };
                let got = (
                    refusal.kind.id(),
                    refusal.kind.rule(),
                    number,
                    message.map(|_| refusal.message.as_str()),
                );
                (got != (*code, *rule, Some(*sentence), *message)).then(|| {
                    format!("{case}: refused as {got:?}, not {code} ({rule}) at sentence {sentence} with {message:?}")
                })
            }
        },
        Read::Strict => {
            let written = parse(&strict_of(form)).expect("a form's strict code parses");
            let said = say_back(&written);
            match read(&as_one_file(&said)) {
                Ok(again) => (canonical(&again) != canonical(&written))
                    .then(|| format!("{case}: its say-back reads back to other strict code")),
                Err(refusal) => Some(format!(
                    "{case}: its say-back is refused as {}",
                    refusal.heading()
                )),
            }
        }
    }
}

fn said_failure(form: &Form) -> Option<String> {
    let said: Vec<String> = match &form.read {
        Read::Refused { .. } => return None,
        Read::Accepted(_) => match check(&english_of(form)) {
            Ok(checked) => checked
                .said_back()
                .into_iter()
                .flat_map(|file| file.lines)
                .collect(),
            Err(refusal) => {
                return Some(format!("{}: refused as {}", form.case, refusal.heading()));
            }
        },
        Read::Strict => say_back(&parse(&strict_of(form)).expect("a form's strict code parses")),
    };
    (said != form.said).then(|| format!("{}: said back as {said:#?}", form.case))
}

fn red_rows(failure: impl Fn(&Form) -> Option<String>) -> (BTreeSet<u8>, Vec<String>) {
    let mut rows = BTreeSet::new();
    let mut failures = Vec::new();
    for form in &FORMS {
        if let Some(failed) = failure(form) {
            rows.insert(form.row);
            failures.push(format!("row {}: {failed}", form.row));
        }
    }
    (rows, failures)
}

#[test]
fn the_reader_gives_each_form_its_row() {
    let (_, failures) = red_rows(reader_failure);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_say_back_gives_each_form_its_row() {
    let (_, failures) = red_rows(said_failure);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn tagged(expect: &str, tag: &str) -> Vec<String> {
    expect
        .lines()
        .filter_map(|line| line.strip_prefix(tag).map(String::from))
        .collect()
}

fn case_failure(form: &Form) -> Option<String> {
    let expect = case_file(form, "expect");
    let refused = matches!(form.read, Read::Refused { .. });
    let wanted = if refused { "refuse" } else { "accept" };
    let mut differs = Vec::new();
    if tagged(&expect, "expect: ") != [wanted] {
        differs.push(format!("not expect: {wanted}"));
    }
    if tagged(&expect, "output: ") != form.output {
        differs.push("other output lines".to_string());
    }
    if tagged(&expect, "says: ") != form.said {
        differs.push("other says lines".to_string());
    }
    if let Read::Refused {
        code,
        rule,
        sentence,
        message,
    } = &form.read
    {
        let heading = tagged(&expect, "diagnostic: ");
        let at = format!(
            "{code} ({rule}) at {}.pap, sentence {sentence} (",
            form.case
        );
        if !matches!(heading.as_slice(), [one] if one.starts_with(&at)) {
            differs.push(format!("no diagnostic line starting {at:?}"));
        }
        if message.is_some_and(|message| tagged(&expect, "message: ") != [message]) {
            differs.push("another message".to_string());
        }
    }
    (!differs.is_empty()).then(|| format!("{}: {}", form.case, differs.join(", ")))
}

#[test]
fn each_form_is_the_case_of_its_name_so_run_and_build_hold_it_to_its_output() {
    let (_, failures) = red_rows(case_failure);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let rows: BTreeSet<u8> = FORMS.iter().map(|form| form.row).collect();
    assert_eq!(rows, (1..=7).collect::<BTreeSet<u8>>());
}

fn red_rows_with(change: Change) -> (BTreeSet<u8>, BTreeSet<u8>) {
    with_the_rule_changed(change, || {
        (red_rows(reader_failure).0, red_rows(said_failure).0)
    })
}

#[test]
fn a_rule_that_allows_a_procedures_result_turns_row_3_red_for_the_reader_and_the_say_back() {
    let (reader, said) = red_rows_with(Change::Allow(Use::Procedure));
    assert_eq!(reader, BTreeSet::from([3]));
    assert_eq!(said, BTreeSet::from([3]));
}

#[test]
fn a_rule_that_allows_the_arguments_turns_row_4_red_for_the_reader() {
    let (reader, said) = red_rows_with(Change::Allow(Use::Arguments));
    assert_eq!(reader, BTreeSet::from([4]));
    assert_eq!(said, BTreeSet::new());
    let arguments = FORMS
        .iter()
        .find(|form| form.case == "e9-adjective-using-the-arguments")
        .expect("row 4");
    let leaked = with_the_rule_changed(Change::Allow(Use::Arguments), || {
        check(&english_of(arguments))
            .err()
            .map(|refusal| refusal.kind.id())
    });
    assert_eq!(leaked, Some("E0101"));
}

#[test]
fn a_rule_that_denies_another_adjective_turns_row_2_red_for_the_reader_and_the_say_back() {
    let (reader, said) = red_rows_with(Change::Deny(Use::Adjective));
    assert_eq!(reader, BTreeSet::from([2]));
    assert_eq!(said, BTreeSet::from([2]));
}
