mod bounded;
mod code_texts;
mod command;
mod common;
pub mod english_cases;
pub mod english_example_runs;
pub mod example_runs;
mod explain_edits;
mod guide_examples;
mod root;

use common::{Scratch, text};
use explain_edits::{Input, Reading, edited_sources};
use pappaya_interp::Reason;
use std::process::Output;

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
    assert_eq!(aborts, 12);
    assert_eq!(changed_diagnostics, 14);
}

#[test]
#[ignore]
fn release_candidate_explanation_sweep() {
    explain_edits::sweep();
}

fn explain_at(scratch: &Scratch, args: &[&str]) -> Output {
    command::pappaya()
        .current_dir(scratch.dir())
        .arg("explain")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn explain_compares_only_changed_readback_lines_and_accepts_layout_edits() {
    let scratch = Scratch::new();
    scratch.file("before.pap", "Say 1.\nSay 2.\nSay 3.\n");
    scratch.file("after.pap", "Say 1.\nSay 4.\nSay 3.\n");
    let diff = explain_at(&scratch, &["--diff", "before.pap", "after.pap"]);
    assert_eq!(diff.status.code(), Some(0), "{}", text(&diff.stderr));
    assert!(diff.stderr.is_empty());
    assert_eq!(
        text(&diff.stdout),
        "- before.pap:2: Say 2.\n+ after.pap:2: Say 4.\n"
    );
    scratch.file("after.pap", "Say   1.\n\nSay 2.\nSay 3.\n");
    let same = explain_at(&scratch, &["--diff", "before.pap", "after.pap"]);
    assert!(same.status.success() && same.stderr.is_empty() && same.stdout.is_empty());
    scratch.file("after.pap", "Say the absent.\n");
    let refused = explain_at(&scratch, &["--diff", "before.pap", "after.pap"]);
    assert_eq!(refused.status.code(), Some(3));
    assert!(refused.stdout.is_empty());
    assert_eq!(refused.stderr, explain_at(&scratch, &["after.pap"]).stderr);
    let missing = explain_at(&scratch, &["--diff", "before.pap", "absent.pap"]);
    assert_eq!(missing.status.code(), Some(66));
    assert!(missing.stdout.is_empty());
}

#[test]
fn explain_lists_access_apart_from_program_text_only_on_request() {
    let scratch = Scratch::new();
    scratch.file("write.pap", "Say 1.\n");
    let text_only = explain_at(&scratch, &["write.pap"]);
    assert_eq!(text(&text_only.stdout), "Say 1.\n");
    let with_access = explain_at(&scratch, &["--reach", "write.pap"]);
    assert!(with_access.status.success() && with_access.stderr.is_empty());
    assert_eq!(
        text(&with_access.stdout),
        "Say 1.\n\nOutside access\nThis program can use standard output.\n"
    );
}

#[test]
fn explain_helps_with_each_public_code_and_distinguishes_an_unknown_code() {
    let scratch = Scratch::new();
    let core = pappaya_diag::Code::ALL
        .iter()
        .map(|code| (code.id(), code.rule(), code.title()));
    let english = pappaya_english::GCode::ALL
        .into_iter()
        .map(|code| (code.id(), code.rule(), code.meaning()));
    let public: Vec<_> = core.chain(english).collect();
    let pinned: Vec<&str> = code_texts::PINNED.iter().map(|(id, _)| *id).collect();
    let ids: Vec<&str> = public.iter().map(|(id, ..)| *id).collect();
    assert_eq!(ids, pinned, "each public code has one pinned explanation");
    for ((id, rule, title), (_, detail)) in public.into_iter().zip(code_texts::PINNED) {
        let out = explain_at(&scratch, &[id]);
        assert!(out.status.success() && out.stderr.is_empty(), "{id}");
        assert_eq!(
            text(&out.stdout),
            format!("{id} ({rule}) {title}\n{detail}\n")
        );
    }
    let unknown = explain_at(&scratch, &["E9999"]);
    assert_eq!(unknown.status.code(), Some(64));
    assert!(unknown.stdout.is_empty());
    assert_eq!(
        text(&unknown.stderr),
        "pappaya: unknown diagnostic code E9999\n"
    );
    scratch.file("E9999/main.pap", "Say 1.\n");
    let folder = explain_at(&scratch, &["E9999"]);
    assert!(folder.status.success());
    assert_eq!(text(&folder.stdout), "File: main.pap\nSay 1.\n");
}

#[test]
fn explanation_positions_count_headings_and_restart_in_each_file() {
    let scratch = Scratch::new();
    for folder in ["old", "new"] {
        scratch.file(&format!("{folder}/main.pap"), "Say the x. Say the y.");
    }
    scratch.file("old/numbers.pap", "# Values\nThe x is 1. The y is 2.\n");
    scratch.file("new/numbers.pap", "# Values\n\nThe x is 1.\nThe y is 3.\n");
    scratch.file("new/empty.pap", "");
    let diff = explain_at(&scratch, &["--diff", "old", "new"]);
    assert!(diff.status.success(), "{}", text(&diff.stderr));
    assert_eq!(
        text(&diff.stdout),
        "- old/numbers.pap:3: The y is 2.\n+ new/numbers.pap:3: The y is 3.\n"
    );
    scratch.file("old/main.pap", "Say 1. Say 2.\n");
    scratch.file("one.pap", "Say 1.\nSay 2.\n");
    let diff = explain_at(&scratch, &["--diff", "one.pap", "old"]);
    assert!(diff.status.success(), "{}", text(&diff.stderr));
    assert_eq!(
        text(&diff.stdout),
        "+ old/numbers.pap:1: # Values\n+ old/numbers.pap:2: The x is 1.\n+ old/numbers.pap:3: The y is 2.\n"
    );
}

#[test]
fn explanation_positions_follow_changes_to_repeated_lines_and_reflowed_sentences() {
    let scratch = Scratch::new();
    scratch.file("a.pap", "# Count\nSay 1. Say 1. Say 3.\n");
    scratch.file("b.pap", "# Count\n\nSay 1.\nSay 2.\nSay 3.\nSay 4.");
    let diff = explain_at(&scratch, &["--diff", "a.pap", "b.pap"]);
    assert!(diff.status.success(), "{}", text(&diff.stderr));
    assert_eq!(
        text(&diff.stdout),
        "- a.pap:3: Say 1.\n+ b.pap:3: Say 2.\n+ b.pap:5: Say 4.\n"
    );
}

#[test]
fn access_is_one_fixed_sentence_for_every_combination_of_inputs() {
    let scratch = Scratch::new();
    let options = [
        ("command arguments", "Let the list be the arguments."),
        ("standard input", "Read a line and call it the reply."),
        ("standard output", "Say 1."),
        ("error output", "Say 2 on standard error."),
        ("files", r#"Write "hello" to the file "never.txt"."#),
    ];
    for mask in 0..32 {
        let (names, sentences): (Vec<_>, Vec<_>) = options
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(bit, option)| (mask & (1 << bit) != 0).then_some(option))
            .unzip();
        let (source, access) = if names.is_empty() {
            (
                "Let the number be 1.".to_string(),
                "This program asks for no outside access.".to_string(),
            )
        } else {
            (
                sentences.join("\n"),
                format!("This program can use {}.", names.join(", ")),
            )
        };
        scratch.file("main.pap", &source);
        let plain = explain_at(&scratch, &["main.pap"]);
        let full = explain_at(&scratch, &["--reach", "main.pap"]);
        assert!(plain.status.success() && full.status.success());
        assert!(plain.stderr.is_empty() && full.stderr.is_empty());
        assert_eq!(
            text(&full.stdout),
            format!("{}\nOutside access\n{access}\n", text(&plain.stdout))
        );
        assert!(access.split_whitespace().count() <= 25);
        assert!(!scratch.dir().join("never.txt").exists());
    }
}

#[cfg(unix)]
#[test]
fn a_dangling_link_named_like_a_code_stays_a_path() {
    let scratch = Scratch::new();
    std::os::unix::fs::symlink("missing.pap", scratch.dir().join("E0100")).unwrap();
    let out = explain_at(&scratch, &["E0100"]);
    assert_eq!(out.status.code(), Some(66));
    assert!(out.stdout.is_empty());
}

#[test]
fn explain_takes_one_file_or_two_files_with_diff_and_refuses_every_other_combination() {
    let scratch = Scratch::new();
    let files = ["a.pap", "b.pap", "c.pap"];
    for file in files {
        scratch.file(file, "Say 1.\n");
    }
    for flags in [&[][..], &["--diff"], &["--reach"], &["--diff", "--reach"]] {
        for count in 0..=files.len() {
            let accepted = match flags {
                ["--diff"] => count == 2,
                ["--diff", "--reach"] => false,
                _ => count == 1,
            };
            for before in 0..=count {
                let args = [&files[..before], flags, &files[before..count]].concat();
                let out = explain_at(&scratch, &args);
                let status = if accepted { 0 } else { 64 };
                assert_eq!(out.status.code(), Some(status), "{args:?}");
                assert_eq!(out.stderr.is_empty(), accepted, "{args:?}");
                assert!(accepted || out.stdout.is_empty(), "{args:?}");
            }
        }
    }
    let extra = explain_at(&scratch, &["--reach", "a.pap", "b.pap"]);
    assert_eq!(
        text(&extra.stderr).lines().next(),
        Some("error: the argument '--reach' cannot be used with '[OTHER]'")
    );
}

fn codes_reported(scratch: &Scratch, file: &str) -> (Option<i32>, Vec<String>) {
    let out = command::pappaya()
        .current_dir(scratch.dir())
        .args(["check", "--json", file])
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut codes: Vec<String> = ["diagnostics", "refusals"]
        .iter()
        .filter_map(|key| report[key].as_array())
        .flatten()
        .map(|found| found["code"].as_str().unwrap().to_string())
        .collect();
    codes.dedup();
    (out.status.code(), codes)
}

fn abort_reported(scratch: &Scratch, file: &str) -> (Option<i32>, String) {
    let out = command::pappaya()
        .current_dir(scratch.dir())
        .args(["run", file])
        .output()
        .unwrap();
    (out.status.code(), text(&out.stderr))
}

#[test]
fn the_advice_for_each_code_leads_from_a_refused_program_to_an_accepted_one() {
    let scratch = Scratch::new();
    let examples = code_texts::examples();
    let mut shown: Vec<&str> = examples.iter().map(|example| &*example.code).collect();
    shown.sort_unstable();
    shown.dedup();
    let mut wanted: Vec<&str> = code_texts::PINNED.iter().map(|(id, _)| *id).collect();
    wanted.retain(|id| *id != "R0005");
    wanted.sort_unstable();
    assert_eq!(shown, wanted, "each code but R0005 has an example");
    for code_texts::Example {
        code,
        refused,
        accepted,
    } in &examples
    {
        let strict = refused.contains("function");
        let file = if strict { "main.papx" } else { "main.pap" };
        scratch.file(file, refused);
        if code.starts_with('R') {
            let (status, report) = abort_reported(&scratch, file);
            assert_eq!(status, Some(2), "{refused}");
            assert!(
                report.contains(&format!(": {code} (")),
                "{refused}: {report}"
            );
        } else {
            assert_eq!(
                codes_reported(&scratch, file),
                (Some(3), vec![code.clone()]),
                "{refused}"
            );
        }
        scratch.file(file, accepted);
        if code.starts_with('R') {
            assert_eq!(
                abort_reported(&scratch, file),
                (Some(0), String::new()),
                "{accepted}"
            );
        } else {
            assert_eq!(
                codes_reported(&scratch, file),
                (Some(0), Vec::new()),
                "{accepted}"
            );
        }
    }
}

#[test]
fn a_call_on_its_own_drops_its_failure_or_gives_it_back_as_g0009_says() {
    let scratch = Scratch::new();
    let check = "To check using n (number), giving number or failure of text:\n1. If the n is 9, give back failure with \"nine\".\n2. Give back the n.\n";
    let dropped = format!("{check}\nWork out the outcome of check using 9.\nSay \"done\".\n");
    let given_back = format!(
        "The program gives back nothing or failure of text.\n{check}\nWork out the result of check using 9 (stopping on failure).\nSay \"done\".\n"
    );
    for (file, source, status, stdout, stderr) in [
        ("dropped.pap", dropped, 0, "done\n", ""),
        ("given-back.pap", given_back, 1, "", "error: nine\n"),
    ] {
        scratch.file(file, &source);
        let output = command::pappaya()
            .current_dir(scratch.dir())
            .args(["run", file])
            .output()
            .expect("the program runs");
        assert_eq!(output.status.code(), Some(status), "{file}");
        assert_eq!(text(&output.stdout), stdout, "{file}");
        assert_eq!(text(&output.stderr), stderr, "{file}");
    }
}

#[test]
fn explain_compares_strict_programs_with_each_other_and_with_english() {
    let scratch = Scratch::new();
    let program = |word: &str| {
        format!("function main(out: Stdout) {{ print(out, \"one\"); print(out, \"{word}\"); }}\n")
    };
    scratch.file("old.papx", &program("two"));
    scratch.file("new.papx", &program("three"));
    scratch.file("laid-out.papx", &program("two").replace("; ", ";\n\n    "));
    scratch.file("same.pap", "Say \"one\".\nSay \"two\".\n");
    let changed = explain_at(&scratch, &["--diff", "old.papx", "new.papx"]);
    assert_eq!(changed.status.code(), Some(0), "{}", text(&changed.stderr));
    assert!(changed.stderr.is_empty());
    assert_eq!(
        text(&changed.stdout),
        "- old.papx:2: Say \"two\".\n+ new.papx:2: Say \"three\".\n"
    );
    for same in ["laid-out.papx", "same.pap"] {
        let out = explain_at(&scratch, &["--diff", "old.papx", same]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{same}");
    }
}

#[test]
fn a_comparison_stops_at_a_refused_program_in_either_place() {
    let scratch = Scratch::new();
    scratch.file("good.pap", "Say 1.\n");
    scratch.file("good.papx", "function main() { }\n");
    scratch.file("refused.pap", "Say the absent.\n");
    scratch.file("refused.papx", "function main() { let a = absent; }\n");
    let group = format!("(1{})", " + 1".repeat(32));
    scratch.file(
        "unsaid.papx",
        &format!(
            "function main() {{ let a = {}; }}\n",
            [&*group; 8].join(" + ")
        ),
    );
    for (refused, reason) in [
        ("refused.pap", "G0005 (E4)"),
        ("refused.papx", "E0101 (R3)"),
        ("unsaid.papx", "(E13.2)"),
    ] {
        let alone = explain_at(&scratch, &[refused]);
        assert_eq!(alone.status.code(), Some(3), "{refused}");
        assert!(text(&alone.stderr).contains(reason), "{refused}");
        for good in ["good.pap", "good.papx"] {
            for operands in [[refused, good], [good, refused]] {
                let out = explain_at(&scratch, &["--diff", operands[0], operands[1]]);
                assert_eq!(out.status.code(), Some(3), "{operands:?}");
                assert!(out.stdout.is_empty(), "{operands:?}");
                assert_eq!(out.stderr, alone.stderr, "{operands:?}");
            }
        }
    }
}

#[test]
fn a_file_named_like_a_code_is_read_as_a_file() {
    let scratch = Scratch::new();
    for name in ["E0100", "E9999"] {
        scratch.file(name, "Say 1.\n");
        for args in [&[name][..], &["--reach", name], &["--diff", name, name]] {
            let out = explain_at(&scratch, args);
            assert_eq!(out.status.code(), Some(64), "{args:?}");
            assert!(out.stdout.is_empty(), "{args:?}");
            assert_eq!(
                text(&out.stderr),
                format!(
                    "pappaya: {name}: Pappaya files end in `.papx` (strict) or `.pap` (exact English)\n"
                ),
                "{args:?}"
            );
        }
    }
    scratch.file("G0001/main.pap", "Say 1.\n");
    let folder = explain_at(&scratch, &["G0001"]);
    assert!(folder.status.success() && folder.stderr.is_empty());
    assert_eq!(text(&folder.stdout), "File: main.pap\nSay 1.\n");
}

#[test]
fn every_kind_of_explanation_reports_a_failed_write_to_standard_output() {
    let scratch = Scratch::new();
    scratch.file("a.pap", "Say 1.\n");
    scratch.file(
        "b.papx",
        "function main(out: Stdout) { print(out, \"b\"); }\n",
    );
    let unwritable = scratch.file("read-only.txt", "");
    for args in [
        &["a.pap"][..],
        &["b.papx"],
        &["--reach", "a.pap"],
        &["--diff", "a.pap", "b.papx"],
        &["E0100"],
    ] {
        let out = command::pappaya()
            .current_dir(scratch.dir())
            .arg("explain")
            .args(args)
            .stdout(std::fs::File::open(&unwritable).unwrap())
            .output()
            .unwrap();
        let unreported = i32::from(pappaya_cli::output::EXIT_UNREPORTED);
        assert_eq!(out.status.code(), Some(unreported), "{args:?}");
        assert!(out.stderr.is_empty(), "{args:?}: {}", text(&out.stderr));
    }
}
