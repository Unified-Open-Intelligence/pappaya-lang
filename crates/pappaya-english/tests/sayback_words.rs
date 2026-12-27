mod common;

use pappaya_check::resolved::{self, Arg, Expr, ExprKind, Operation, Place, Step, Stmt, Ty};
use pappaya_english::{SourceFile, check, read, same_program, say_back};
use pappaya_fixtures::guide as guide_examples;
use pappaya_syntax::lexer::{Tok, lex};
use pappaya_syntax::{ast::Program, parse, render};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

#[test]
fn the_step_is_free_but_each_word_of_the_text_counts() {
    let line = "3.2.1. If the score is at least 70 (70 is included) and the pass mark is more than 2 (2 is not included), say";
    assert_eq!(words(line), 23);
    assert_eq!(overlong(&format!("{line} \"two words\".")), None);
    assert_eq!(overlong(&format!("{line} \"three words here\".")), Some(26));
    assert_eq!(words("Say the 'out_0'."), 3);
    assert_eq!(words("Say 2.5."), 2);
}

#[test]
fn a_text_never_supplies_a_program_name() {
    let strict = parse(r#"function main() { let note = "next_1"; var x: Int = 1; }"#).unwrap();
    let names = written_names(&strict, None);
    for line in [r#"Say "Int? var out_0"."#, r#"Say "a \"quoted\" ?"."#] {
        assert_eq!(leak(line, &names), None);
    }
    for word in ["'next_1'", "'answer_0'", "'add_1'", "'checked_add'"] {
        assert_eq!(leak(&format!("Say the {word}."), &names), Some(word));
    }
    assert_eq!(leak("Say (x -> y).", &names), Some("->"));
    for word in [
        "Int",
        "Float",
        "String",
        "Bool",
        "Unit",
        "var",
        "?",
        "{",
        "}",
        "->",
        "out_0",
        "in_0",
        "err_0",
        "fs_0",
        "add_1",
        "next_1",
        "answer_0",
        "checked_add",
    ] {
        assert_eq!(leak(&format!("Say ({word})."), &names), Some(word));
    }
}

#[test]
fn a_quoted_internal_name_must_belong_to_the_author() {
    let local = parse("function main() { let out_0 = 1; }").unwrap();
    let said = say_back(&local);
    assert!(said[0].contains("'out_0'"));
    assert_eq!(leak(&said[0], &written_names(&local, None)), None);
    let files = english("For each n from 1 to 2, say n.");
    let counting = read(&files).unwrap();
    let names = written_names(&counting, Some(&files));
    assert_eq!(leak("Say the 'next_1'.", &names), Some("'next_1'"));
    assert_eq!(leak("Say the 'out_0'.", &names), Some("'out_0'"));
    let files = english("Let the 'next_1' be 5.\nSay the 'next_1'.");
    let names = written_names(&read(&files).unwrap(), Some(&files));
    assert_eq!(leak("Say the 'next_1'.", &names), None);
}

#[test]
fn a_quoted_choice_option_can_end_with_a_number() {
    let files = english("Each level is one of: 'Level.Tier_2' or red.");
    let mut problems = Vec::new();
    record_english("level", &files, &mut problems);
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn a_builtin_call_cannot_supply_a_quoted_local_name() {
    let call = parse("function main() { let value = checked_add(1, 2); }").unwrap();
    let local = parse("function main() { let checked_add = 1; }").unwrap();
    let name = "Say the 'checked_add'.";
    assert_eq!(
        leak(name, &written_names(&call, None)),
        Some("'checked_add'")
    );
    let sentence = &say_back(&local)[0];
    assert!(sentence.contains("'checked_add'"));
    assert_eq!(leak(sentence, &written_names(&local, None)), None);
}

#[test]
fn a_program_can_name_a_value_var_or_a_procedure_int() {
    let files = english("To int:\n1. Say 1.\nInt.\nLet the foo var be 4.\nSay the foo var.");
    let mut problems = Vec::new();
    record_english("names", &files, &mut problems);
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn the_verb_follows_the_left_kind_even_in_a_mixed_condition() {
    let good = "Let the xs be a list of 1 and 2.\nIf the xs are the xs and 2 is 2, say \"yes\".";
    let program = read(&english(good)).unwrap();
    assert!(grammar(&program, good).is_ok());
    let swapped = good.replace("xs are", "xs is").replace("2 is", "2 are");
    assert!(check(&english(&swapped)).unwrap().matches_strict(&program));
    assert!(grammar(&program, &swapped).is_err());
    assert!(grammar(&program, &good.replace("xs are", "xs is")).is_err());
    assert!(grammar(&program, &good.replace("2 is 2", "2 is 3")).is_err());
}

#[test]
fn an_incomplete_choice_needs_a_checked_completion_with_the_same_readback_so_far() {
    let source = "Each size is one of: small or large.\nLet the size be small.\nDepending on the size:\n1. If it is small, say \"S\".\n";
    let program = read(&english(source)).unwrap();
    let text = say_back(&program).join("\n");
    let full = format!("{source}2. If it is large, say \"L\".\n");
    assert!(grammar(&program, &text).is_err());
    assert!(grammar_with_completion(&program, &text, Some(source)).is_err());
    let refused = guide_examples::Example {
        location: "choices.md:20".into(),
        language: guide_examples::Language::English,
        program: source.into(),
        status: Some(3),
        ..Default::default()
    };
    let mut answers = [guide_examples::Example {
        location: "choices.md:10".into(),
        program: full.clone(),
        status: Some(0),
        ..refused.clone()
    }];
    let completion = chapter_completion(&refused, &answers);
    assert_eq!(completion, Some(full.as_str()));
    assert!(grammar_with_completion(&program, &text, completion).is_ok());
    answers[0].location = "other.md:10".into();
    assert_eq!(chapter_completion(&refused, &answers), None);
    answers[0].location = "choices.md:10".into();
    answers[0].program = full.replace("say", "print");
    assert_eq!(chapter_completion(&refused, &answers), None);
    assert!(grammar_with_completion(&program, &text, Some(&full.replace("S", "X"))).is_err());
}

fn overlong(line: &str) -> Option<usize> {
    let count = words(line);
    (count > 25).then_some(count)
}

fn words(line: &str) -> usize {
    let mut parts = line.split_whitespace();
    let Some(first) = parts.next() else { return 0 };
    let step = first.strip_suffix('.').is_some_and(|n| {
        n.split('.')
            .all(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
    });
    parts.count() + usize::from(!step)
}

fn outside_text(source: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut chars = source.char_indices().peekable();
    std::iter::from_fn(move || {
        while let Some((i, c)) = chars.next() {
            match c {
                '"' => {
                    while let Some((_, next)) = chars.next() {
                        match next {
                            '"' => break,
                            '\\' => {
                                chars.next();
                            }
                            _ => {}
                        }
                    }
                    continue;
                }
                '\'' => {
                    chars.by_ref().find(|&(_, next)| next == '\'');
                }
                '?' | '{' | '}' => {}
                '-' if source[i..].starts_with("->") => {
                    chars.next();
                }
                'a'..='z' | 'A'..='Z' | '0'..='9' | '_' => {
                    while chars
                        .next_if(|(_, c)| c.is_ascii_alphanumeric() || *c == '_')
                        .is_some()
                    {}
                }
                _ => continue,
            }
            return Some((
                i,
                &source[i..chars.peek().map_or(source.len(), |&(end, _)| end)],
            ));
        }
        None
    })
}

fn quoted(word: &str) -> Option<&str> {
    word.strip_prefix('\'')?.strip_suffix('\'')
}

fn written_names(program: &Program, files: Option<&[SourceFile]>) -> BTreeSet<String> {
    let tokens = lex(&render(program)).unwrap();
    let mut names = BTreeSet::new();
    for pair in tokens.windows(2) {
        let Tok::Ident(name) = &pair[0].tok else {
            continue;
        };
        if pair[1].tok == Tok::LParen && pappaya_check::is_reserved_builtin(name) {
            continue;
        }
        if files.is_some()
            && name.rsplit_once('_').is_some_and(|(_, suffix)| {
                !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
            })
        {
            continue;
        }
        names.insert(name.clone());
    }
    if let Some(files) = files {
        for file in files {
            for (_, word) in outside_text(&file.text) {
                if let Some(name) = quoted(word) {
                    names.extend(name.split('.').map(str::to_owned));
                }
            }
        }
    }
    names
}

fn has_word(name: &str, word: &str) -> bool {
    let mut start = 0;
    for (i, c) in name.char_indices().chain([(name.len(), '_')]) {
        if c == '_' || c.is_ascii_uppercase() {
            if name[start..i].eq_ignore_ascii_case(word) {
                return true;
            }
            start = i + usize::from(c == '_');
        }
    }
    false
}

fn leak<'a>(line: &'a str, names: &BTreeSet<String>) -> Option<&'a str> {
    outside_text(line).map(|(_, word)| word).find(|word| {
        if let Some(name) = quoted(word) {
            return name.split('.').any(|part| !names.contains(part));
        }
        match *word {
            "Int" | "Float" | "String" | "Bool" | "Unit" | "var" => !names
                .iter()
                .any(|name| name != word && has_word(name, word)),
            "?" | "{" | "}" | "->" => true,
            _ => word.contains('_'),
        }
    })
}

fn english(text: &str) -> [SourceFile; 1] {
    [SourceFile {
        name: "main.pap".into(),
        text: text.into(),
    }]
}

fn list_equalities(program: &resolved::Program) -> (usize, usize) {
    let mut total = 0;
    let mut positive = 0;
    for function in program.functions() {
        each_expr(&function.body.statements, &mut |expr| {
            if let ExprKind::Binary {
                operation: Operation::Equality(op),
                left,
                ..
            } = &expr.kind
                && matches!(left.ty, Ty::List(_))
            {
                total += 1;
                positive += usize::from(*op == pappaya_syntax::ast::Equality::Eq);
            }
        });
    }
    (total, positive)
}

fn grammar(program: &Program, text: &str) -> Result<(), String> {
    grammar_with_completion(program, text, None)
}

fn grammar_with_completion(
    program: &Program,
    text: &str,
    completion: Option<&str>,
) -> Result<(), String> {
    let files = english(text);
    let back = read(&files).map_err(|err| err.code().to_string())?;
    if !same_program(program, &back) {
        return Err("reads back to different strict code".into());
    }
    let checked = match pappaya_check::check(&back) {
        Ok(typed) => typed,
        Err(_)
            if pappaya_check::check(program).is_err()
                && !outside_text(text).any(|(_, word)| matches!(word, "is" | "are")) =>
        {
            return Ok(());
        }
        Err(_) => {
            let Some(full) = completion else {
                return Err("cannot check the kinds of the readback".into());
            };
            let full = read(&english(full)).map_err(|err| err.code().to_string())?;
            pappaya_check::check(&full).map_err(|_| "the completion must pass the checker")?;
            let full_text = say_back(&full).join("\n");
            if !full_text.starts_with(&format!("{text}\n")) {
                return Err("the completion changes the readback before the missing step".into());
            }
            return grammar(&full, &full_text);
        }
    };
    let (total, positive) = list_equalities(&checked);
    let verbs: Vec<_> = outside_text(text).filter(|(_, w)| *w == "are").collect();
    if verbs.len() != total {
        return Err(format!(
            "{} uses of are for {total} list comparisons",
            verbs.len()
        ));
    }
    for (i, _) in verbs {
        let end = i + 3;
        let mut changed = text.to_string();
        if text[end..].starts_with(" not ") {
            changed.replace_range(end..end + 4, "");
        } else {
            changed.insert_str(end, " not");
        }
        let checked = check(&english(&changed)).map_err(|err| err.code().to_string())?;
        let (after, other) = list_equalities(&checked.in_strict_code().program);
        if after != total || other.abs_diff(positive) != 1 {
            return Err(format!("are at byte {i} does not compare lists"));
        }
    }
    Ok(())
}

fn record(
    name: &str,
    program: Program,
    files: Option<&[SourceFile]>,
    completion: Option<&str>,
    problems: &mut Vec<String>,
) {
    let lines = say_back(&program);
    let names = written_names(&program, files);
    for (i, line) in lines.iter().enumerate() {
        if let Some(count) = overlong(line) {
            problems.push(format!("{name}:{} {count} words", i + 1));
        }
        if let Some(word) = leak(line, &names) {
            problems.push(format!("{name}:{} leaked {word}", i + 1));
        }
    }
    if let Err(problem) = grammar_with_completion(&program, &lines.join("\n"), completion) {
        problems.push(format!("{name}: {problem}"));
    }
}

fn record_english(name: &str, files: &[SourceFile], problems: &mut Vec<String>) {
    match read(files) {
        Ok(program) => record(name, program, Some(files), None, problems),
        Err(err) => problems.push(format!("{name}: {}", err.code())),
    }
}

fn source(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn cases(problems: &mut Vec<String>) -> usize {
    let mut count = 0;
    for entry in fs::read_dir(common::cases_dir()).unwrap() {
        let expectation = entry.unwrap().path();
        if expectation.extension().is_none_or(|s| s != "expect")
            || !source(&expectation).lines().any(|s| s == "expect: accept")
        {
            continue;
        }
        count += 1;
        let name = expectation.file_stem().unwrap().to_str().unwrap();
        if let Some(files) = common::written_english(name) {
            record_english(name, &files, problems);
        } else {
            let strict = source(&expectation.with_extension("papx"));
            record(name, parse(&strict).unwrap(), None, None, problems);
        }
    }
    count
}

fn examples(dir: &Path, problems: &mut Vec<String>) -> usize {
    let mut count = 0;
    for entry in fs::read_dir(dir).unwrap() {
        let program = entry.unwrap().path();
        let name = program.to_str().unwrap();
        if program.is_dir() {
            count += examples(&program, problems);
        } else if program.extension().is_some_and(|s| s == "papx") {
            count += 1;
            record(
                name,
                parse(&source(&program)).unwrap(),
                None,
                None,
                problems,
            );
        } else if program.extension().is_some_and(|s| s == "pap") {
            count += 1;
            record_english(name, &english(&source(&program)), problems);
        }
    }
    count
}

fn chapter_completion<'a>(
    example: &guide_examples::Example,
    programs: &'a [guide_examples::Example],
) -> Option<&'a str> {
    if example.status != Some(3) {
        return None;
    }
    let (chapter, _) = example.location.rsplit_once(':')?;
    programs
        .iter()
        .find(|other| {
            other.language == guide_examples::Language::English
                && other.status == Some(0)
                && other
                    .location
                    .rsplit_once(':')
                    .is_some_and(|(page, _)| page == chapter)
                && other.program.starts_with(&example.program)
        })
        .map(|other| other.program.as_str())
}

#[test]
fn the_cases_examples_and_guide_read_as_short_english() {
    let mut problems = Vec::new();
    let cases = cases(&mut problems);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let examples = examples(&root.join("examples"), &mut problems);
    let ignore_case = Command::new("git")
        .current_dir(&root)
        .args(["config", "--bool", "core.ignorecase"])
        .output()
        .is_ok_and(|found| found.stdout.trim_ascii() == b"true");
    let mut guide = 0;
    let programs =
        guide_examples::examples_in(&root.join(guide_examples::GUIDE), ignore_case).unwrap();
    for example in &programs {
        if example.language == guide_examples::Language::English {
            let files = english(&example.program);
            match read(&files) {
                Ok(program) => {
                    guide += 1;
                    let completion = chapter_completion(example, &programs);
                    record(
                        &example.location,
                        program,
                        Some(&files),
                        completion,
                        &mut problems,
                    );
                }
                Err(why)
                    if example.status == Some(3)
                        && example
                            .stderr
                            .as_deref()
                            .and_then(|s| s.split_whitespace().next())
                            == Some(why.code()) => {}
                Err(why) => problems.push(format!("{}: {}", example.location, why.code())),
            }
        }
        for (name, text) in &example.english {
            record_english(
                &format!("{} {name}", example.location),
                &english(text),
                &mut problems,
            );
        }
    }
    assert!(
        cases > 0 && examples > 0 && guide > 0,
        "cases {cases}, examples {examples}, guide {guide}"
    );
    problems.sort();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn each_expr(stmts: &[Stmt], visit: &mut dyn FnMut(&Expr)) {
    for stmt in stmts {
        match stmt {
            Stmt::Let { value, .. } | Stmt::Expr(value) => walk(value, visit),
            Stmt::Assign { target, value } => {
                place(target, visit);
                walk(value, visit);
            }
            Stmt::Return { value, .. } => value.iter().for_each(|v| walk(v, visit)),
            Stmt::If {
                arms, otherwise, ..
            } => {
                for (cond, body) in arms {
                    walk(cond, visit);
                    each_expr(body, visit);
                }
                each_expr(otherwise, visit);
            }
            Stmt::While { condition, body } => {
                walk(condition, visit);
                each_expr(body, visit);
            }
            Stmt::For { list, body, .. } => {
                walk(list, visit);
                each_expr(body, visit);
            }
            Stmt::Match { scrutinee, cases } => {
                walk(scrutinee, visit);
                cases.iter().for_each(|case| each_expr(&case.body, visit));
            }
        }
    }
}

fn place(target: &Place, visit: &mut dyn FnMut(&Expr)) {
    for step in &target.steps {
        if let Step::Index(index) = step {
            walk(index, visit);
        }
    }
}

fn walk(expr: &Expr, visit: &mut dyn FnMut(&Expr)) {
    pappaya_syntax::deep(|| {
        visit(expr);
        match &expr.kind {
            ExprKind::Literal(_) | ExprKind::Local(_) | ExprKind::None => {}
            ExprKind::Negate(_, value)
            | ExprKind::Not(value)
            | ExprKind::Try(value)
            | ExprKind::Field { record: value, .. }
            | ExprKind::Wrapped { value, .. } => walk(value, visit),
            ExprKind::Binary { left, right, .. } => {
                walk(left, visit);
                walk(right, visit);
            }
            ExprKind::Index { list, index } => {
                walk(list, visit);
                walk(index, visit);
            }
            ExprKind::Call { args, .. } => {
                for arg in args {
                    match arg {
                        Arg::Value(value) => walk(value, visit),
                        Arg::Inout(target) => place(target, visit),
                    }
                }
            }
            ExprKind::Record { fields, .. } => fields.iter().for_each(|(_, v)| walk(v, visit)),
            ExprKind::Variant { values, .. } | ExprKind::List(values) => {
                values.iter().for_each(|v| walk(v, visit))
            }
        }
    })
}
