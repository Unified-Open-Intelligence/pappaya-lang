mod root;

use std::process::{Command, Output};

fn run(script: &str) -> Output {
    Command::new("bash")
        .args(["-c", script, "variants"])
        .arg(root::repo_root().join("ci/refusal-variants.sh"))
        .arg(env!("CARGO_BIN_EXE_pappaya"))
        .output()
        .expect("bash runs the variant checks")
}

#[test]
fn each_refusal_has_its_reason_and_a_passing_neighbor() {
    let output = run(r#"source "$1" "$2""#);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn a_second_error_or_a_failed_process_cannot_supply_the_first_reason() {
    let correct = "no form of exact English fits this sentence";
    for (status, stdout, message, expected) in [
        (3, "", "wrong reason", "expected: no form"),
        (
            3,
            "",
            "no form of exact English",
            "expected: fits this sentence",
        ),
        (3, "leak", correct, "unexpected stdout"),
        (1, "", correct, "expected exit 3"),
        (0, "", correct, "expected exit 3"),
    ] {
        let script = format!(
            r#"
substitute() {{
    printf '%s' '{stdout}'
    printf '%s\n' 'G0001 (E11) at case.pap, sentence 1 (case.pap:1:1): Display "hello".' '  {message}' '  = fix: {correct}' '' 'G0005 (E4) at case.pap, sentence 2 (case.pap:2:1): Say the missing.' '  {correct}' >&2
    return {status}
}}
source "$1" substitute"#
        );
        let output = run(&script);
        let error = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{error}");
        assert!(error.contains(expected), "{error}");
    }
}
