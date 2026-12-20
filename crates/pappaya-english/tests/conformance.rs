pub mod common;
mod refusal_rules;
mod spans;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use common::{cases_dir, written_english_in};
use pappaya_check::resolved;
use pappaya_diag::Span;
use pappaya_english::{
    Checked, Origins, READING_STOPPED, Refusal, Refused, SaidFile, SourceFile, Where, canonical,
    check, check_all, read, say_back,
};
use pappaya_fixtures::boundaries::programs as boundary_programs;
use pappaya_syntax::ast::{Item, Program};
use pappaya_syntax::spans_of;
use refusal_rules::broken_refusal_rule;

struct Case {
    name: String,
    lines: Vec<String>,
    english: Option<Vec<SourceFile>>,
    written: bool,
    strict: Option<String>,
}

impl Case {
    fn tagged(&self, tag: &str) -> Vec<String> {
        self.lines
            .iter()
            .filter_map(|line| {
                line.strip_prefix(tag)
                    .map(|rest| rest.strip_prefix(' ').unwrap_or(rest).to_string())
            })
            .collect()
    }

    fn accepted(&self) -> bool {
        self.lines.iter().any(|l| l == "expect: accept")
    }
}

fn says_files(case_name: &str, lines: &[String]) -> Vec<SourceFile> {
    let mut files: Vec<SourceFile> = Vec::new();
    for line in lines {
        if let Some(file) = line.strip_prefix("says-file: ") {
            files.push(SourceFile {
                name: file.to_string(),
                text: String::new(),
            });
        } else if let Some(said) = line.strip_prefix("says: ") {
            if files.is_empty() {
                files.push(SourceFile {
                    name: format!("{case_name}.pap"),
                    text: String::new(),
                });
            }
            let file = files.last_mut().expect("a file");
            file.text.push_str(said);
            file.text.push('\n');
        }
    }
    files
}

fn load(expect: &Path) -> Case {
    let name = expect
        .file_stem()
        .expect("stem")
        .to_string_lossy()
        .into_owned();
    let lines: Vec<String> = fs::read_to_string(expect)
        .expect("readable case")
        .lines()
        .map(String::from)
        .collect();
    let papx = expect.with_extension("papx");
    let english = written_english_in(expect.parent().expect("case directory"), &name);
    let strict_lines: Vec<String> = lines
        .iter()
        .filter_map(|l| l.strip_prefix("strict:"))
        .map(|l| l.strip_prefix(' ').unwrap_or(l).to_string())
        .collect();
    let strict = if papx.exists() {
        Some(fs::read_to_string(&papx).expect("readable strict"))
    } else if strict_lines.is_empty() {
        None
    } else {
        Some(strict_lines.join("\n"))
    };
    let written = english.is_some();
    let english = english.or_else(|| Some(says_files(&name, &lines)));
    Case {
        name,
        lines,
        english,
        written,
        strict,
    }
}

fn cases() -> Vec<Case> {
    let mut paths: Vec<PathBuf> = fs::read_dir(cases_dir())
        .expect("conformance folder")
        .map(|entry| entry.expect("folder entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "expect"))
        .collect();
    paths.sort();
    paths.iter().map(|p| load(p)).collect()
}

fn expected_sayback(case: &Case) -> Vec<String> {
    let unmapped = case.tagged("unmapped:");
    if unmapped.is_empty() {
        case.tagged("says:")
    } else {
        unmapped
    }
}

fn expected_said_files(case: &Case) -> Vec<SaidFile> {
    says_files(&case.name, &case.lines)
        .into_iter()
        .map(|file| SaidFile {
            name: file.name,
            lines: file.text.lines().map(String::from).collect(),
        })
        .collect()
}

fn listing_failure(case: &Case) -> Option<String> {
    let says = case.tagged("says:");
    if says.is_empty() {
        return Some(format!("{}: has no `says` lines", case.name));
    }
    (case.tagged("unmapped:") == says).then(|| {
        format!(
            "{}: its `unmapped` lines are its `says` lines: list them once, as `says`",
            case.name
        )
    })
}

fn said_text(said: &[SaidFile]) -> String {
    said.iter()
        .map(|file| format!("{}:\n{}", file.name, file.lines.join("\n")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn as_files(said: &[SaidFile]) -> Vec<SourceFile> {
    said.iter()
        .map(|file| SourceFile {
            name: file.name.clone(),
            text: file.lines.join("\n"),
        })
        .collect()
}

fn first_difference(want: &str, got: &str) -> String {
    let want: Vec<&str> = want.lines().collect();
    let got: Vec<&str> = got.lines().collect();
    let at = want
        .iter()
        .zip(&got)
        .position(|(w, g)| w != g)
        .unwrap_or(want.len().min(got.len()));
    format!(
        "    line {}\n      want: {}\n      got:  {}",
        at + 1,
        want.get(at).unwrap_or(&"(no line)"),
        got.get(at).unwrap_or(&"(no line)")
    )
}

fn shown(refusal: &Refusal) -> String {
    format!("\n    {refusal}")
}

fn fix_line_failure(case: &Case) -> Option<String> {
    case.tagged("fix:").first().map(|fix| {
        format!(
            "{}: `fix: {fix}` is a `fix:` line, and an accepted program has no refusal to fix",
            case.name
        )
    })
}

fn accept_failure(case: &Case) -> Option<String> {
    if !case.tagged("control:").is_empty() {
        return Some(format!(
            "{}: an accepted case has a `control:` line",
            case.name
        ));
    }
    if let Some(problem) = fix_line_failure(case) {
        return Some(problem);
    }
    if let Some(problem) = listing_failure(case) {
        return Some(problem);
    }
    let Some(files) = case.english.as_ref() else {
        return Some(format!("{}: has no English to read", case.name));
    };
    let program = match read(files) {
        Ok(program) => program,
        Err(refusal) => return Some(format!("{}: refused{}", case.name, shown(&refusal))),
    };
    let checked = match check(files) {
        Ok(checked) => checked,
        Err(refusal) => {
            return Some(format!(
                "{}: refused by the core{}",
                case.name,
                shown(&refusal)
            ));
        }
    };
    let Some(strict_source) = case.strict.as_ref() else {
        return Some(format!(
            "{}: has no strict code to compare with: add `strict:` lines or a `.papx` file",
            case.name
        ));
    };
    let strict = match pappaya_syntax::parse(strict_source) {
        Ok(strict) => strict,
        Err(error) => {
            return Some(format!(
                "{}: strict code does not parse: {error:?}",
                case.name
            ));
        }
    };
    let said_in_files = checked.said_back();
    let expected_in_files = expected_said_files(case);
    if said_in_files != expected_in_files {
        return Some(format!(
            "{}: says back otherwise with the source map\n{}",
            case.name,
            first_difference(&said_text(&expected_in_files), &said_text(&said_in_files))
        ));
    }
    if let Some(problem) = strict_text_failure(&program, checked) {
        return Some(format!("{}: {problem}", case.name));
    }
    let (want, got) = (canonical(&strict), canonical(&program));
    if want != got {
        return Some(format!(
            "{}: maps to other strict code\n{}",
            case.name,
            first_difference(&want, &got)
        ));
    }
    let said = say_back(&program);
    if case.written {
        let expected = expected_sayback(case).join("\n");
        if said.join("\n") != expected {
            return Some(format!(
                "{}: says back otherwise\n{}",
                case.name,
                first_difference(&expected, &said.join("\n"))
            ));
        }
    }
    let said_alone = vec![SourceFile {
        name: format!("{}-said.pap", case.name),
        text: said.join("\n"),
    }];
    if let Err(problem) = accepted_back(&case.name, &said_alone, &got) {
        return Some(problem);
    }
    match accepted_back(&case.name, &as_files(&said_in_files), &got) {
        Err(problem) => Some(problem),
        Ok(back) => said_again_failure(&case.name, &said_in_files, &back.said_back()),
    }
}

fn said_again_failure(
    name: &str,
    said_in_files: &[SaidFile],
    again: &[SaidFile],
) -> Option<String> {
    (again != said_in_files).then(|| {
        format!(
            "{name}: its say-back with the source map says back otherwise\n{}",
            first_difference(&said_text(said_in_files), &said_text(again))
        )
    })
}

fn same_but_sentences(left: &resolved::Program, right: &resolved::Program) -> bool {
    let without_sentences = |program: &resolved::Program| {
        program.clone().respanned(|span| Span {
            sentence: None,
            ..span
        })
    };
    without_sentences(left) == without_sentences(right)
}

fn unwritten_main(program: &Program) -> Option<&Item> {
    program.items.iter().find(|item| {
        matches!(item, Item::Function(function) if function.name.text == "main" && function.body.stmts.is_empty())
    })
}

struct Unplaced {
    found: Vec<Span>,
    expected: Vec<Span>,
}

fn unplaced(files: &[SourceFile]) -> Option<(Unplaced, Unplaced)> {
    let mapped = read(files).ok()?;
    let origins = Origins::read(files);
    let unwritten = unwritten_main(&mapped);
    let mapped_spans = Unplaced {
        found: spans_of(&mapped)
            .into_iter()
            .filter(|span| origins.of(*span).is_none())
            .collect(),
        expected: unwritten.map(item_spans).unwrap_or_default(),
    };
    let mut strict_spans = Unplaced {
        found: Vec::new(),
        expected: Vec::new(),
    };
    if let Ok(checked) = check(files) {
        let strict = checked.in_strict_code();
        strict_spans.found = spans::every_span_of(&strict.program)
            .into_iter()
            .filter(|span| strict.origins.of(*span).is_none())
            .collect();
        if unwritten.is_some() {
            strict_spans.expected = vec![strict.program.function(strict.program.main()).span];
        }
    }
    Some((mapped_spans, strict_spans))
}

fn item_spans(item: &Item) -> Vec<Span> {
    spans_of(&Program {
        items: vec![item.clone()],
    })
}

fn strict_text_failure(program: &Program, checked: Checked) -> Option<String> {
    let strict = pappaya_syntax::render(program);
    match pappaya_syntax::parse(&strict) {
        Err(error) => Some(format!(
            "its strict code does not parse back, so `run` and `build` cannot place their reports in it: {}\n{strict}",
            error.message
        )),
        Ok(parsed) if canonical(&parsed) != canonical(program) => Some(format!(
            "its strict code parses back to another program\n{strict}"
        )),
        Ok(parsed) => match pappaya_check::check(&parsed) {
            Err(errors) => Some(format!(
                "its strict code is refused by the core when parsed back: {}\n{strict}",
                errors
                    .iter()
                    .map(|e| e.message.clone())
                    .collect::<Vec<_>>()
                    .join("; ")
            )),
            Ok(own) => {
                let placed = checked.in_strict_code();
                (placed.text != strict || !same_but_sentences(&placed.program, &own)).then(|| {
                    format!(
                        "its checked program, placed in its strict code, is not what the core gives that strict code\n{strict}"
                    )
                })
            }
        },
    }
}

fn accepted_back(name: &str, files: &[SourceFile], mapped: &str) -> Result<Checked, String> {
    let checked = check(files)
        .map_err(|refusal| format!("{name}: its say-back is refused{}", shown(&refusal)))?;
    let back = canonical(&read(files).expect("a program the core accepts reads"));
    match back == mapped {
        true => Ok(checked),
        false => Err(format!(
            "{name}: its say-back maps to other strict code\n{}",
            first_difference(mapped, &back)
        )),
    }
}

#[test]
fn a_say_back_that_maps_but_that_the_core_refuses_fails_the_round_trip() {
    let said = [SourceFile {
        name: "said.pap".to_string(),
        text: "Let the x be 1.\nSet the x to 2.\n".to_string(),
    }];
    let mapped = canonical(&read(&said).expect("it maps"));
    let refusal = check(&said).err().expect("the core refuses it");
    assert_eq!(refusal.code(), "E0200");
    let failure = accepted_back("probe", &said, &mapped)
        .err()
        .expect("the round trip fails");
    assert!(
        failure.starts_with("probe: its say-back is refused\n    E15 at said.pap, sentence 2"),
        "{failure}"
    );
}

fn refuse_failure(case: &Case, excepted: bool) -> Option<String> {
    let Some(files) = case.english.as_ref() else {
        return Some(format!("{}: has no English to read", case.name));
    };
    let refused = match check_all(files) {
        Ok(_) => return Some(format!("{}: accepted", case.name)),
        Err(refused) => refused,
    };
    let expected = match expected_refusals(&case.lines) {
        Ok(expected) => expected,
        Err(problem) => return Some(format!("{}: {problem}", case.name)),
    };
    let want: Vec<&str> = expected.list.iter().map(|e| e.heading.as_str()).collect();
    let got: Vec<String> = refused.refusals.iter().map(Refusal::heading).collect();
    if want != got {
        return Some(format!(
            "{}: another list of refusals\n{}{}",
            case.name,
            first_difference(&want.join("\n"), &got.join("\n")),
            listed(&refused)
        ));
    }
    if expected.stopped != refused.stopped {
        return Some(format!(
            "{}: the reading {} at the cap (a `stop: {READING_STOPPED}` line says it does){}",
            case.name,
            if refused.stopped {
                "stops"
            } else {
                "does not stop"
            },
            listed(&refused)
        ));
    }
    for (refusal, expected) in refused.refusals.iter().zip(&expected.list) {
        if let Some(broken) = broken_refusal_rule(refusal) {
            return Some(format!("{}: {broken}", case.name));
        }
        if let Some(problem) = refusal_differs(refusal, expected) {
            return Some(format!("{}: {problem}\n{}", case.name, shown(refusal)));
        }
    }
    if let Some(problem) = control_failure(files, &refused, &expected.list, excepted) {
        return Some(format!("{}: {problem}", case.name));
    }
    refused
        .refusals
        .iter()
        .find_map(|refusal| fix_failure(files, &refused, refusal))
        .map(|problem| format!("{}: {problem}", case.name))
}

fn control_failure(
    files: &[SourceFile],
    refused: &Refused,
    expected: &[Expected],
    excepted: bool,
) -> Option<String> {
    let mut controls = expected
        .iter()
        .enumerate()
        .filter_map(|(i, entry)| entry.control.as_deref().map(|sentence| (i, sentence)));
    let explicit = controls.next();
    if controls.next().is_some() {
        return Some("a case has more than one `control:` line".into());
    }
    let fix = expected
        .iter()
        .enumerate()
        .find_map(|(i, entry)| entry.fix.as_deref().map(|sentence| (i, sentence)));
    let Some((index, sentence)) = explicit.or(fix) else {
        return (!excepted).then(|| "no control or fix for this refusal".into());
    };
    if excepted {
        return Some("a case with a control is still in the exception table".into());
    }
    let single = SourceFile {
        name: "control.pap".into(),
        text: sentence.into(),
    };
    if Origins::read(&[single]).said().len() != 1 {
        return Some("the control must be one sentence".into());
    }
    let replaced = match with_the_fix(files, &refused.refusals[index], sentence) {
        Ok(replaced) => replaced,
        Err(problem) => return Some(problem),
    };
    check(&replaced)
        .err()
        .map(|why| format!("control refused: {}", shown(&why)))
}

fn listed(refused: &Refused) -> String {
    refused.refusals.iter().map(shown).collect()
}

fn fix_failure(files: &[SourceFile], refused: &Refused, refusal: &Refusal) -> Option<String> {
    let fix = refusal.fix.as_deref()?;
    let fixed = match with_the_fix(files, refusal, fix) {
        Ok(fixed) => fixed,
        Err(problem) => return Some(problem),
    };
    let others: Vec<(&str, &str)> = refused
        .refusals
        .iter()
        .filter(|other| other.at != refusal.at)
        .map(|other| (other.code(), other.sentence.as_str()))
        .collect();
    let left = check_all(&fixed).err()?;
    left.refusals
        .iter()
        .find(|after| !others.contains(&(after.code(), after.sentence.as_str())))
        .map(|after| {
            format!(
                "`{fix}` in the refused sentence's place leaves a refusal the program did not have{}",
                shown(after)
            )
        })
}

fn step_number_length(sentence: &str) -> usize {
    sentence
        .find(' ')
        .filter(|&at| {
            let number = &sentence[..at];
            number.ends_with('.') && number.chars().all(|c| c.is_ascii_digit() || c == '.')
        })
        .map_or(0, |at| at + 1)
}

fn with_the_fix(
    files: &[SourceFile],
    refusal: &Refusal,
    fix: &str,
) -> Result<Vec<SourceFile>, String> {
    let Where::Sentence(place) = &refusal.at else {
        return Err("a heading's refusal shows a fix".to_string());
    };
    let mut fixed = files.to_vec();
    let file = fixed
        .iter_mut()
        .find(|file| file.name == place.file)
        .ok_or_else(|| format!("no file {}", place.file))?;
    let mut lines: Vec<String> = file.text.split('\n').map(str::to_string).collect();
    let at = usize::try_from(place.line).map_err(|e| e.to_string())? - 1;
    let line = lines
        .get_mut(at)
        .ok_or_else(|| format!("no line {}", place.line))?;
    let start = usize::try_from(place.col).map_err(|e| e.to_string())? - 1;
    let before: String = line.chars().take(start).collect();
    let written: String = line.chars().skip(start).collect();
    let sentence = refusal.sentence.as_str();
    let Some(after) = written.strip_prefix(sentence) else {
        return Err(format!(
            "`{sentence}` is not written whole on line {}",
            place.line
        ));
    };
    let step = &sentence[..step_number_length(sentence)];
    *line = format!("{before}{step}{fix}{after}");
    file.text = lines.join("\n");
    Ok(fixed)
}

struct Expected {
    heading: String,
    message: Option<String>,
    shapes: Vec<String>,
    readings: Vec<String>,
    fix: Option<String>,
    control: Option<String>,
}

struct ExpectedList {
    list: Vec<Expected>,
    stopped: bool,
}

fn expected_refusals(lines: &[String]) -> Result<ExpectedList, String> {
    let mut expected: Vec<Expected> = Vec::new();
    let mut stopped = false;
    for line in lines {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.strip_prefix(' ').unwrap_or(value).to_string();
        if stopped
            && matches!(
                key,
                "diagnostic" | "message" | "shape" | "reading" | "fix" | "control"
            )
        {
            return Err(format!("`{key}:` comes after the `stop:` line"));
        }
        if key == "stop" {
            if value != READING_STOPPED {
                return Err(format!(
                    "`stop: {value}` is not the line `{READING_STOPPED}`"
                ));
            }
            stopped = true;
            continue;
        }
        if key == "diagnostic" {
            if let Some(bare) = expected.last().filter(|last| last.message.is_none()) {
                return Err(format!("`{}` has no `message:` line", bare.heading));
            }
            expected.push(Expected {
                heading: value,
                message: None,
                shapes: Vec::new(),
                readings: Vec::new(),
                fix: None,
                control: None,
            });
            continue;
        }
        if !matches!(key, "message" | "shape" | "reading" | "fix" | "control") {
            continue;
        }
        let Some(owner) = expected.last_mut() else {
            return Err(format!("`{key}:` comes before any `diagnostic:` line"));
        };
        match key {
            "message" if owner.message.is_some() => {
                return Err(format!("`{}` has two `message:` lines", owner.heading));
            }
            "message" => owner.message = Some(value),
            "control" if owner.control.is_some() => {
                return Err(format!("`{}` has two `control:` lines", owner.heading));
            }
            "control" => owner.control = Some(value),
            "fix" if owner.fix.is_some() => {
                return Err(format!("`{}` has two `fix:` lines", owner.heading));
            }
            "fix" => owner.fix = Some(value),
            "shape" => owner.shapes.push(value),
            _ => owner.readings.push(value),
        }
    }
    match expected.last() {
        None => Err("there is no `diagnostic:` line".to_string()),
        Some(bare) if bare.message.is_none() => {
            Err(format!("`{}` has no `message:` line", bare.heading))
        }
        Some(_) => Ok(ExpectedList {
            list: expected,
            stopped,
        }),
    }
}

fn refusal_differs(refusal: &Refusal, expected: &Expected) -> Option<String> {
    if expected.message.as_deref() != Some(refusal.message.as_str()) {
        return Some(format!(
            "the refusal `{}` says another message\n{}",
            expected.heading,
            first_difference(expected.message.as_deref().unwrap_or(""), &refusal.message)
        ));
    }
    let shapes: Vec<String> = refusal.shapes.iter().map(|s| s.to_string()).collect();
    if shapes != expected.shapes {
        return Some(format!(
            "the refusal `{}` shows other shapes (each is a `shape:` line after its `diagnostic:`)\n{}",
            expected.heading,
            first_difference(&expected.shapes.join("\n"), &shapes.join("\n"))
        ));
    }
    if refusal.readings != expected.readings {
        return Some(format!(
            "the refusal `{}` lists other readings (each is a `reading:` line after its `diagnostic:`)\n{}",
            expected.heading,
            first_difference(&expected.readings.join("\n"), &refusal.readings.join("\n"))
        ));
    }
    if refusal.fix != expected.fix {
        return Some(format!(
            "the refusal `{}` shows another fix (a `fix:` line after its `diagnostic:`)\n{}",
            expected.heading,
            first_difference(
                expected.fix.as_deref().unwrap_or("(no fix)"),
                refusal.fix.as_deref().unwrap_or("(no fix)")
            )
        ));
    }
    None
}

fn report(kind: &str, total: usize, failures: Vec<String>) {
    let passed = total - failures.len();
    assert!(
        failures.is_empty(),
        "{}\n{passed} of {total} {kind} cases pass",
        failures.join("\n")
    );
}

#[test]
fn long_lists_calls_and_kinds_keep_their_mapping_and_round_trip() {
    for expect in boundary_programs() {
        let case = load(&expect);
        assert!(case.accepted() && case.written);
        if let Some(problem) = accept_failure(&case) {
            panic!("{problem}");
        }
        let strict = pappaya_syntax::parse(case.strict.as_ref().expect("strict code")).unwrap();
        assert_eq!(say_back(&strict), expected_sayback(&case), "{}", case.name);
        let (mapped, strict) = unplaced(case.english.as_ref().unwrap()).expect("mapped program");
        assert_eq!(mapped.found, mapped.expected, "{}", case.name);
        assert_eq!(strict.found, strict.expected, "{}", case.name);
    }
}

#[test]
fn every_accept_case_reads_to_its_strict_program() {
    let accepted: Vec<Case> = cases().into_iter().filter(Case::accepted).collect();
    assert!(!accepted.is_empty(), "no accept cases found");
    let failures: Vec<String> = accepted.iter().filter_map(accept_failure).collect();
    report("accept", accepted.len(), failures);
}

fn control_exception(row: &str) -> Option<&str> {
    let cells = row.strip_prefix("| `")?.strip_suffix(" |")?;
    let (name, reason) = cells.split_once("` | ")?;
    (!name.trim().is_empty() && !reason.trim().is_empty() && !reason.contains('|')).then_some(name)
}

#[test]
fn every_control_exception_needs_a_name_and_a_reason() {
    assert_eq!(control_exception("| `a` | A heading. |"), Some("a"));
    for row in [
        "| `a` |",
        "| `a` |   |",
        "| `` | A heading. |",
        "| `a` | | x |",
    ] {
        assert_eq!(control_exception(row), None);
    }
}

fn control_exceptions(readme: &str) -> BTreeSet<&str> {
    let (_, table) = readme
        .split_once("| Refused case awaiting a control | Reason |\n|---|---|\n")
        .expect("control exceptions table");
    let mut exceptions = BTreeSet::new();
    for row in table.lines().take_while(|row| !row.is_empty()) {
        let name = control_exception(row).unwrap_or_else(|| panic!("bad control exception: {row}"));
        assert!(
            exceptions.insert(name),
            "{name}: duplicate control exception"
        );
    }
    exceptions
}

#[test]
fn every_refuse_case_is_refused_as_stated() {
    let refused: Vec<Case> = cases().into_iter().filter(|c| !c.accepted()).collect();
    assert!(!refused.is_empty(), "no refuse cases found");
    let readme = fs::read_to_string(cases_dir().join("README.md")).expect("English cases README");
    let mut exceptions = control_exceptions(&readme);
    let mut failures: Vec<String> = refused
        .iter()
        .filter_map(|case| refuse_failure(case, exceptions.remove(case.name.as_str())))
        .collect();
    failures.extend(
        exceptions
            .into_iter()
            .map(|name| format!("{name}: no such refused case")),
    );
    report("refuse", refused.len(), failures);
}

const STRICT_WORDS: [&str; 22] = [
    "Int", "Float", "String", "Bool", "Unit", "IoError", "List", "Option", "Result", "Ok", "Err",
    "None", "Some", "let", "var", "inout", "sink", "function", "match", "return", "struct", "enum",
];

fn strict_words_in(text: &str) -> Vec<&'static str> {
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
        .collect();
    let mut found: Vec<&'static str> = STRICT_WORDS
        .iter()
        .copied()
        .filter(|strict| words.contains(strict))
        .collect();
    for symbol in ["`?`", "`_`", "->", "::"] {
        if text.contains(symbol) {
            found.push(symbol);
        }
    }
    found
}

fn without_quoted_from(text: &str, sentence: &str) -> String {
    let pieces: Vec<&str> = text.split('\'').collect();
    let mut out = String::new();
    for (at, piece) in pieces.iter().enumerate() {
        let quoted = at % 2 == 1 && at + 1 < pieces.len();
        if !(quoted && sentence.contains(&format!("'{piece}'"))) {
            out.push_str(piece);
            out.push(' ');
        }
    }
    out
}

#[test]
fn every_refusal_is_in_the_writers_words() {
    let mut problems = Vec::new();
    for case in cases().iter().filter(|case| !case.accepted()) {
        let Some(files) = &case.english else { continue };
        let Err(refused) = check_all(files) else {
            problems.push(format!("{}: is not refused", case.name));
            continue;
        };
        for refusal in &refused.refusals {
            let shown = refusal.message.clone();
            let strict = strict_words_in(&without_quoted_from(&shown, &refusal.sentence));
            if !strict.is_empty() {
                problems.push(format!(
                    "{}: {} uses strict code's {}: {shown}",
                    case.name,
                    refusal.code(),
                    strict.join(", ")
                ));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn a_refuse_case_expects_its_refusals_in_order_with_their_messages_shapes_and_readings() {
    let lines = |given: &[&str]| -> Vec<String> { given.iter().map(|l| l.to_string()).collect() };
    let expected = expected_refusals(&lines(&[
        "diagnostic: first",
        "message: a",
        "shape: Say V.",
        "reading: If (true and true) or false, say 1.",
        "reading: If true and (true or false), say 1.",
        "diagnostic: second",
        "message: b",
    ]))
    .expect("two refusals");
    assert_eq!(expected.list.len(), 2);
    assert!(!expected.stopped);
    let first = &expected.list[0];
    assert_eq!(first.heading, "first");
    assert_eq!(first.message.as_deref(), Some("a"));
    assert_eq!(first.shapes, ["Say V."]);
    assert_eq!(
        first.readings,
        [
            "If (true and true) or false, say 1.",
            "If true and (true or false), say 1."
        ]
    );
    let second = &expected.list[1];
    assert_eq!(
        (second.heading.as_str(), second.message.as_deref()),
        ("second", Some("b"))
    );
    assert!(second.shapes.is_empty() && second.readings.is_empty());
    let stopped = expected_refusals(&lines(&[
        "diagnostic: first",
        "message: a",
        &format!("stop: {READING_STOPPED}"),
    ]))
    .expect("one refusal and the stop line");
    assert!(stopped.stopped);
    let refused = |given: &[&str]| expected_refusals(&lines(given)).is_err();
    assert!(refused(&["message: a"]));
    assert!(refused(&["reading: If true, say 1.", "diagnostic: first"]));
    assert!(refused(&["diagnostic: first"]));
    assert!(refused(&["diagnostic: first", "message: a", "message: b"]));
    assert!(refused(&[
        "diagnostic: first",
        "diagnostic: second",
        "message: b"
    ]));
    assert!(refused(&[
        "diagnostic: first",
        "message: a",
        "stop: reading stopped"
    ]));
    assert!(refused(&[
        "diagnostic: first",
        "message: a",
        &format!("stop: {READING_STOPPED}"),
        "diagnostic: second",
        "message: b"
    ]));
    assert!(refused(&[]));
}

#[test]
fn a_fix_line_fails_an_accept_case_and_belongs_to_a_refusal_in_a_refuse_case() {
    let accepted = Case {
        name: "fixed".to_string(),
        lines: vec!["expect: accept".to_string(), "fix: Say 1.".to_string()],
        english: None,
        written: false,
        strict: None,
    };
    let failure = fix_line_failure(&accepted);
    assert!(failure.is_some());
    assert_eq!(accept_failure(&accepted), failure);
    let lines = |given: &[&str]| -> Vec<String> { given.iter().map(|l| l.to_string()).collect() };
    let expected = expected_refusals(&lines(&["diagnostic: first", "message: a", "fix: Say 1."]))
        .expect("one refusal");
    assert_eq!(expected.list[0].fix.as_deref(), Some("Say 1."));
    assert!(
        expected_refusals(&lines(&["fix: Say 1.", "diagnostic: first", "message: a"])).is_err()
    );
    assert!(
        expected_refusals(&lines(&[
            "diagnostic: first",
            "message: a",
            "fix: Say 1.",
            "fix: Say 2."
        ]))
        .is_err()
    );
}

#[test]
fn a_fix_goes_in_the_refused_sentences_place_after_its_step_number() {
    assert_eq!(step_number_length("1.2. Say the totl."), 5);
    assert_eq!(step_number_length("Say the totl."), 0);
    assert_eq!(step_number_length("Say 1. Say 2."), 0);
}

#[test]
fn the_strict_word_check_finds_strict_words() {
    assert_eq!(
        strict_words_in("expected String, found Int; declare it with `var`"),
        ["Int", "String", "var"]
    );
    assert!(strict_words_in("the x was made with Let, so it cannot change").is_empty());
    assert_eq!(strict_words_in("add a `_` case"), ["`_`"]);
    let quoted = "'List' names a kind built in: rename 'List'";
    assert!(strict_words_in(&without_quoted_from(quoted, "Each 'List' has no fields.")).is_empty());
    assert_eq!(
        strict_words_in(&without_quoted_from(quoted, "Each pet has no fields.")),
        ["List"]
    );
}

#[test]
fn every_span_of_every_case_that_maps_has_its_sentence_but_an_unwritten_main() {
    let mut mapped = 0;
    for case in cases() {
        let Some(english) = &case.english else {
            continue;
        };
        if let Some((mapped_spans, strict_spans)) = unplaced(english) {
            mapped += 1;
            assert_eq!(
                mapped_spans.found, mapped_spans.expected,
                "{}: mapped",
                case.name
            );
            assert_eq!(
                strict_spans.found, strict_spans.expected,
                "{}: strict code",
                case.name
            );
        }
    }
    assert!(mapped > 300, "only {mapped} conformance programs mapped");
}

#[test]
fn a_new_refusal_needs_a_control_that_checks_at_the_same_place() {
    let mut case = load(&cases_dir().join("e1-commentary-refused.expect"));
    case.name = "a-new-case".into();
    case.lines.retain(|line| !line.starts_with("control:"));
    assert_eq!(refuse_failure(&case, true), None);
    let missing = refuse_failure(&case, false).expect("no control");
    assert!(
        missing.contains("a-new-case") && missing.contains("control"),
        "{missing}"
    );
    case.lines.push("control: Say the missing.".into());
    let broken = refuse_failure(&case, false).expect("a refused control");
    assert!(
        broken.contains("a-new-case") && broken.contains("G0005"),
        "{broken}"
    );
    case.lines.pop();
    for invalid in ["", "Say 7. Say 8."] {
        case.lines.push(format!("control: {invalid}"));
        let problem = refuse_failure(&case, false).expect("one sentence");
        assert!(problem.contains("a-new-case"), "{problem}");
        case.lines.pop();
    }
    case.lines.push("control: Say 7.".into());
    assert_eq!(refuse_failure(&case, false), None);
    assert!(refuse_failure(&case, true).is_some());
    case.lines.push("control: Say 8.".into());
    assert!(refuse_failure(&case, false).is_some());
}
