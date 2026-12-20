use std::fs;
use std::path::{Path, PathBuf};

use crate::forms::{Forms, Reading, Spot};
use crate::ir::{Cmp, Cond, ProcRef, Stmt, Val};
use crate::lex::lex;
use crate::near_forms::held_back;
use crate::scope::{Area, Ctx, Globals, Local, ProcInfo};
use crate::{SourceFile, checked, english_files_in};

fn globals(procedures: &[(&str, &str, usize)]) -> Globals {
    let mut globals = Globals::default();
    for &(key, strict, arity) in procedures {
        globals.procs.insert(
            key.to_string(),
            ProcInfo {
                strict: strict.to_string(),
                arity,
            },
        );
    }
    globals
}

fn holding_the_total(globals: &Globals) -> Ctx<'_> {
    Ctx {
        globals,
        locals: vec![Local {
            strict: "total".to_string(),
            quoted: false,
            made_at: None,
        }],
        area: Area::Main,
    }
}

fn meanings(sentence: &str, ctx: &Ctx<'_>) -> Vec<Reading> {
    let toks = lex(sentence);
    Forms::new(&toks, ctx, 0, false, Spot::Sentence).readings()
}

fn found(sentence: &str, ctx: &Ctx<'_>) -> (Vec<Stmt>, Vec<Stmt>) {
    let toks = lex(sentence);
    let forms = Forms::new(&toks, ctx, 0, false, Spot::Sentence);
    (forms.exact_statements(), forms.near_statements())
}

fn the_total() -> Val {
    Val::Local("total".to_string())
}

fn one_statement(readings: Vec<Reading>) -> Stmt {
    match readings.as_slice() {
        [Reading::Stmt(stmt)] => stmt.clone(),
        other => panic!("one meaning, not {other:#?}"),
    }
}

#[test]
fn print_and_show_have_one_meaning_each_a_say() {
    let globals = Globals::default();
    let ctx = holding_the_total(&globals);
    let printed = one_statement(meanings("Print \"hello\"", &ctx));
    assert!(
        matches!(&printed, Stmt::Say { value: Val::Text(text), error: false, no_end: false } if text == "hello"),
        "{printed:#?}"
    );
    let shown = one_statement(meanings("Show the total", &ctx));
    assert!(
        matches!(&shown, Stmt::Say { value, error: false, no_end: false } if *value == the_total()),
        "{shown:#?}"
    );
}

#[test]
fn greater_than_has_one_meaning_more_than() {
    let globals = Globals::default();
    let ctx = holding_the_total(&globals);
    let stmt = one_statement(meanings(
        "If the total is greater than 3, say \"big\"",
        &ctx,
    ));
    let Stmt::If {
        arms,
        otherwise: None,
    } = &stmt
    else {
        panic!("an if, not {stmt:#?}");
    };
    assert!(
        matches!(&arms[..], [arm] if matches!(&arm.cond, Cond::Compare(Cmp::Gt, subject, Val::Int(3), _) if *subject == the_total())),
        "{stmt:#?}"
    );
}

#[test]
fn increase_has_one_meaning_split_at_its_first_by() {
    let globals = Globals::default();
    let ctx = holding_the_total(&globals);
    let sentence = "Increase the total by 6 divided by 2 (the remainder is dropped)";
    let stmt = one_statement(meanings(sentence, &ctx));
    assert!(
        matches!(&stmt, Stmt::Add { place, value: Val::Op(..) } if *place == the_total()),
        "{stmt:#?}"
    );
    let (exact, near) = found(sentence, &ctx);
    assert_eq!((exact.len(), near.len()), (0, 1));
}

#[test]
fn a_call_of_the_programs_procedure_is_kept_beside_the_say_it_reads_as() {
    let globals = globals(&[("show total", "show_total", 0)]);
    let ctx = holding_the_total(&globals);
    let (exact, near) = found("Show total", &ctx);
    assert!(
        matches!(&exact[..], [Stmt::Call { proc: ProcRef::User(name), args }] if name == "show_total" && args.is_empty()),
        "{exact:#?}"
    );
    assert!(
        matches!(&near[..], [Stmt::Say { value, .. }] if *value == the_total()),
        "{near:#?}"
    );
    assert_eq!(one_statement(meanings("Show total", &ctx)), exact[0]);
}

#[test]
fn a_call_whose_say_reading_fails_has_one_meaning() {
    let globals = globals(&[("print out", "print_out", 1)]);
    let ctx = holding_the_total(&globals);
    let (exact, near) = found("Print out using \"a\"", &ctx);
    assert_eq!((exact.len(), near.len()), (1, 0));
    assert!(
        matches!(one_statement(meanings("Print out using \"a\"", &ctx)), Stmt::Call { proc: ProcRef::User(name), .. } if name == "print_out")
    );
}

#[test]
fn print_alone_is_still_a_builtin_name() {
    let files = [SourceFile {
        name: "main.pap".to_string(),
        text: "To print using line (text):\n1. Say the line.\n\nPrint using \"a\".\n".to_string(),
    }];
    let first_code = || crate::check(&files).err().expect("refused").kind.id();
    assert_eq!(held_back(first_code), "G0006");
    assert_eq!(first_code(), "G0006");
}

#[test]
fn greater_than_with_and_and_or_has_two_meanings() {
    let globals = Globals::default();
    let ctx = holding_the_total(&globals);
    let readings = meanings(
        "If the total is greater than 3 and the total is 5 or the total is 1, say \"x\"",
        &ctx,
    );
    assert_eq!(readings.len(), 2, "{readings:#?}");
}

fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/english-conformance")
}

const NEAR_FORM_CASES: [&str; 5] = [
    "e10-print-is-said-as-say",
    "e10-show-is-said-as-say",
    "e6-greater-than",
    "e8-increase-is-said-as-add",
    "e11-greater-than-with-and-and-or",
];

fn programs_of(name: &str, expect: &str) -> Vec<Vec<SourceFile>> {
    let dir = cases_dir();
    let mut programs = Vec::new();
    let file = dir.join(format!("{name}.pap"));
    let folder = dir.join(name);
    if file.is_file() {
        programs.push(vec![SourceFile {
            name: format!("{name}.pap"),
            text: fs::read_to_string(&file).expect("a readable case"),
        }]);
    } else if folder.is_dir() {
        let files = english_files_in(&folder).expect("a case folder the CLI reads");
        programs.push(
            files
                .into_iter()
                .map(|file| SourceFile {
                    text: fs::read_to_string(folder.join(&file)).expect("a readable file"),
                    name: file,
                })
                .collect(),
        );
    }
    let said: String = expect
        .lines()
        .filter_map(|line| line.strip_prefix("says: "))
        .map(|line| format!("{line}\n"))
        .collect();
    if !said.is_empty() && !expect.contains("\nsays-file: ") {
        programs.push(vec![SourceFile {
            name: "said.pap".to_string(),
            text: said,
        }]);
    }
    programs
}

fn outcome(files: &[SourceFile]) -> Result<String, Vec<String>> {
    match checked(files, pappaya_check::check, None) {
        Ok(program) => Ok(program.in_strict_code().text),
        Err(refused) => Err(refused
            .refusals
            .iter()
            .map(|refusal| {
                format!(
                    "{}\n{}\n{:?}\n{:?}",
                    refusal.heading(),
                    refusal.message,
                    refusal.shapes,
                    refusal.readings
                )
            })
            .collect()),
    }
}

#[test]
fn every_case_reads_as_it_did_before_the_near_forms_but_the_near_form_cases() {
    let mut names: Vec<String> = fs::read_dir(cases_dir())
        .expect("the cases folder")
        .filter_map(|entry| {
            let name = entry.expect("an entry").file_name();
            name.to_str()?.strip_suffix(".expect").map(String::from)
        })
        .collect();
    names.sort();
    let mut read = 0;
    let mut changed = Vec::new();
    for name in &names {
        let expect = fs::read_to_string(cases_dir().join(format!("{name}.expect")))
            .expect("a readable expectation");
        for files in programs_of(name, &expect) {
            read += 1;
            let before = held_back(|| outcome(&files));
            let after = outcome(&files);
            if before != after {
                changed.push(name.clone());
                assert!(
                    before.is_err(),
                    "{name}: accepted before the near forms, so its strict code must not change"
                );
            }
        }
    }
    changed.dedup();
    assert_eq!(changed, sorted(&NEAR_FORM_CASES));
    assert!(
        read > names.len(),
        "{read} programs read from {} cases",
        names.len()
    );
}

fn sorted(names: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
    names.sort();
    names
}

#[test]
fn display_is_still_refused_with_say_as_its_fix() {
    let files = [SourceFile {
        name: "main.pap".to_string(),
        text: "Display \"hello\".\n".to_string(),
    }];
    let refusal = crate::check(&files).err().expect("refused");
    assert_eq!(refusal.kind.id(), "G0001");
    assert_eq!(refusal.fix.as_deref(), Some("Say \"hello\"."));
}
