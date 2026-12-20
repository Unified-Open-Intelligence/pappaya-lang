mod command;

use std::fs;
use std::process::Output;

use pappaya_cli::conformance::Workspace;

const UNKNOWN_FORM: [&str; 2] = [
    r#"G0001 (E11) at case.pap, sentence 1 (case.pap:1:1): Display "hello"."#,
    "  no form of exact English fits this sentence",
];
const MISSING_NAME: [&str; 2] = [
    "G0005 (E4) at case.pap, sentence 2 (case.pap:2:1): Say the missing.",
    "  nothing named `the missing` exists here: a name is made in an earlier sentence",
];
const DROPPED_REMAINDER: [&str; 2] = [
    "G0009 (E5) at case.pap, sentence 1 (case.pap:1:1): Say 7 divided by 2.",
    "  dividing whole numbers drops the remainder, and nothing in this sentence says so",
];

fn check(source: &str) -> Output {
    let work = Workspace::create_in(&std::env::temp_dir()).expect("fresh case folder");
    fs::write(work.folder().join("case.pap"), source).expect("write case.pap");
    command::pappaya()
        .current_dir(work.folder())
        .args(["check", "case.pap"])
        .output()
        .expect("run pappaya check")
}

fn first_refusal<'a>(status: Option<i32>, stdout: &[u8], stderr: &'a str) -> Option<[&'a str; 2]> {
    if status != Some(3) || !stdout.is_empty() {
        return None;
    }
    let mut lines = stderr.lines();
    Some([lines.next()?, lines.next()?])
}

#[test]
fn check_reports_the_first_unresolved_sentence_and_its_reason() {
    for (source, expected) in [
        ("Display \"hello\".\nSay the missing.\n", UNKNOWN_FORM),
        ("Say \"hello\".\nSay the missing.\n", MISSING_NAME),
        ("Say 7 divided by 2.\n", DROPPED_REMAINDER),
    ] {
        let output = check(source);
        let stderr = std::str::from_utf8(&output.stderr).expect("UTF-8 diagnostic");
        assert_eq!(
            first_refusal(output.status.code(), &output.stdout, stderr),
            Some(expected),
            "{source}{output:?}"
        );
    }
}

#[test]
fn check_accepts_both_repairs_silently() {
    for source in [
        "The missing is \"hello\".\nSay the missing.\n",
        "Say 7 divided by 2 (the remainder is dropped).\n",
    ] {
        let output = check(source);
        assert!(output.status.success(), "{source}{output:?}");
        assert!(
            output.stdout.is_empty() && output.stderr.is_empty(),
            "{source}{output:?}"
        );
    }
}

#[test]
fn only_the_complete_first_reason_at_the_right_location_counts() {
    let [header, reason] = UNKNOWN_FORM;
    let valid = UNKNOWN_FORM.join("\n");
    let later = MISSING_NAME.join("\n");
    let both = format!("{valid}\n\n{later}\n");
    assert_eq!(first_refusal(Some(3), b"", &both), Some(UNKNOWN_FORM));
    for stderr in [
        format!("{header}\n{}", MISSING_NAME[1]),
        format!("{header}\n  no form of exact English"),
        format!("{valid} fragment"),
        format!("{header}\n  = fix: {reason}"),
        format!("{header}\n  wrong reason\n  = fix: {reason}\n\n{valid}"),
        format!("{later}\n\n{valid}"),
        valid.replace("sentence 1", "sentence 0"),
        valid.replace(":1:1", ":2:1"),
        valid.replace(":1:1", ":1:0"),
        valid.replace("case.pap", "elsewhere.pap"),
    ] {
        assert_ne!(
            first_refusal(Some(3), b"", &stderr),
            Some(UNKNOWN_FORM),
            "{stderr}"
        );
    }
    for status in [None, Some(0), Some(1), Some(2)] {
        assert_eq!(first_refusal(status, b"", &valid), None);
    }
    assert_eq!(first_refusal(Some(3), b"leak", &valid), None);
}
