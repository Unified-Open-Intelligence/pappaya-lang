mod bounded;
mod command;
mod common;
pub mod english_cases;
pub mod english_example_runs;
pub mod example_runs;
mod explain_edits;
mod guide_examples;
mod root;

use explain_edits::{Input, Reading, edited_sources};
use pappaya_interp::Reason;

const LAST: &str = "Say the item at position 1 in the xs.";
const SAME_LINE: &str =
    "Let the xs be a list of 4. Say \"ok\". Say the item at position 1 in the xs.";

#[test]
fn only_verified_attribution_can_vary_between_sources() {
    let original = Reading::single(SAME_LINE);
    let before = original.replay(&[Input::default()]).remove(0);
    assert_eq!(before.raw.stdout, b"ok\n");
    assert_eq!(before.raw.status, 2);
    assert!(before.diagnostic.contains("main.pap:1:38"));
    for (changed, col, quoted) in [
        (SAME_LINE.replacen("Say", "Print", 1), 40, LAST.into()),
        (
            SAME_LINE.replace(LAST, &LAST.replace("Say", "Show")),
            38,
            LAST.replace("Say", "Show"),
        ),
    ] {
        let other = Reading::single(&changed);
        assert_eq!(original.explain, other.explain);
        assert_eq!(original.strict.text, other.strict.text);
        let after = other.replay(&[Input::default()]).remove(0);
        assert!(
            after
                .diagnostic
                .contains(&format!("main.pap:1:{col}): {quoted}"))
        );
        assert_ne!(before.raw, after.raw);
        assert!(before.same_behaviour(&after));
        let mut forged = after.clone();
        forged.raw.stderr = before.raw.stderr.clone();
        assert!(!before.same_behaviour(&forged));
        forged.diagnostic = before.diagnostic.clone();
        assert!(!before.same_behaviour(&forged));
    }
}

#[test]
fn a_unicode_heading_and_multiple_sentences_keep_their_own_places() {
    let source = format!("# Café\n{}", SAME_LINE.replace("ok", "Δ🌱"));
    let first = Reading::single(&source);
    let second = Reading::single(&source.replacen("Say", "Print", 1));
    assert_eq!(first.explain, second.explain);
    let left = first.replay(&[Input::default()]).remove(0);
    let right = second.replay(&[Input::default()]).remove(0);
    assert!(
        left.diagnostic
            .contains("chapter Café, sentence 3 (main.pap:2:38)")
    );
    assert!(
        right
            .diagnostic
            .contains("chapter Café, sentence 3 (main.pap:2:40)")
    );
    assert!(left.same_behaviour(&right));
}

#[test]
fn diagnostic_looking_user_output_is_still_program_output() {
    let program = |value| {
        let source = format!(
            "Say \"R0002 (R15) at main.pap:{value}:1\" on standard error without a line end.\n{SAME_LINE}"
        );
        Reading::single(&source)
            .replay(&[Input::default()])
            .remove(0)
    };
    let before = program(1);
    assert_eq!(before.stderr, b"R0002 (R15) at main.pap:1:1");
    let after = program(2);
    assert_eq!(before.diagnostic, after.diagnostic);
    assert!(!before.same_behaviour(&after));
}

#[test]
fn different_operations_reasons_files_status_or_values_fail() {
    let run = |text: &str| Reading::single(text).observe(&Input::default());
    let program = Reading::single(
        "If the number of items in the arguments is 0, say 7 divided by 0 (the remainder is dropped). Say 1 divided by 0 (the remainder is dropped).",
    );
    let before = program.observe(&Input::default());
    let different = program.observe(&Input {
        args: vec!["x".into()],
        ..Input::default()
    });
    assert_eq!(before.raw.stdout, different.raw.stdout);
    assert_eq!(before.raw.status, different.raw.status);
    assert_eq!(before.abort().reason, different.abort().reason);
    assert_ne!(before.abort().span, different.abort().span);
    assert!(!before.same_behaviour(&different));
    let mut changed = before.clone();
    changed.abort_mut().reason = Reason::NoItem {
        position: 2,
        items: 1,
    };
    assert!(!before.same_behaviour(&changed));
    let mut changed = before.clone();
    changed.raw.status = 1;
    assert!(!before.same_behaviour(&changed));
    assert!(!run("Say 1 plus 2.").same_behaviour(&run("Say 1 minus 2.")));
    assert!(
        !run("Write \"a\" to the file \"out\".")
            .same_behaviour(&run("Write \"b\" to the file \"out\"."))
    );
}

#[test]
fn edits_include_text_unicode_and_each_single_bracket_site() {
    let source = "é(Show) \"Say\".";
    let edits = edited_sources(source);
    assert!(
        edits
            .iter()
            .any(|edit| edit.apply(source) == "é(Print) \"Say\".")
    );
    assert!(
        edits
            .iter()
            .any(|edit| edit.apply(source) == "é(Show) \"Print\".")
    );
    assert_eq!(
        edits
            .iter()
            .filter(|edit| edit.apply(source) == "é((Show) \"Say\".")
            .count(),
        2
    );
    assert_eq!(
        edits
            .iter()
            .filter(|edit| edit.apply(source) == "éShow) \"Say\".")
            .count(),
        1
    );
    assert_eq!(edits.len(), 2 * (source.chars().count() + 1) + 2 + 2 + 3);
}

#[test]
fn corpus_and_inputs_are_accounted_for() {
    let inventory = explain_edits::corpus();
    let mut aborts = 0;
    let mut changed_diagnostics = 0;
    for sample in inventory {
        let reading = Reading::new(sample.source.clone());
        let mut replay = sample.name.starts_with("docs/guide/09-maths.md:");
        for input in &sample.inputs {
            let observed = reading.observe(input);
            input.assert_baseline(&observed);
            if observed.raw.status == 2 {
                aborts += 1;
                replay = true;
                if sample.name == "examples/times-table.pap" {
                    assert_eq!(
                        observed.raw.stdout,
                        b"9223372036854775807 x 1 = 9223372036854775807\n"
                    );
                    assert!(
                        observed
                            .diagnostic
                            .contains("sentence 8 (times-table.pap:9:1): 1.1.2. Say")
                    );
                }
            }
        }
        if replay {
            changed_diagnostics += explain_edits::check_sample(&sample);
        }
    }
    assert_eq!(aborts, 10);
    assert_eq!(changed_diagnostics, 10);
}

#[test]
#[ignore]
fn release_candidate_explanation_sweep() {
    explain_edits::sweep();
}
