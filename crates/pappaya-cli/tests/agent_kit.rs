mod agent_kit_maker;
mod bounded;
mod command;
mod guide_examples;
mod root;
mod runnable;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use agent_kit_maker::{
    BINARY, Block, CASES, CHAPTERS, COLUMNS, FENCE, Fault, Fresh, GUIDE, LLMS, Outcome, Program,
    REFUSED, REFUSED_STATUS, RUN, SIBLING, Stray, blocks, case_code, english_chapters, executed,
    finished, label_faults, listed, llms, program_of, read, rendered, screened, strays,
};
use regex::Regex;
use root::repo_root;

const SKILL: &str = "docs/agents/skill/SKILL.md";
const KIT_README: &str = "docs/agents/README.md";
const EXAMPLES: &str = "examples";
const SKILL_COMMANDS: [&str; 4] = ["build", "check", "explain", "run"];
const SHOWING_COMMANDS: [&str; 2] = ["check", "explain"];

#[derive(Debug, Clone, PartialEq)]
enum How {
    Command(Vec<String>),
    Run,
    Built,
}

fn built(program: &Program) -> Result<(Fresh, PathBuf), String> {
    screened(program)?;
    let fresh = Fresh::new();
    fresh.place(&program.file, program.text.as_bytes());
    let mut build = command::pappaya();
    build.arg("build").arg(&program.file).arg("-o").arg(BINARY);
    let (_, stderr, status) = finished(build, "", fresh.folder());
    fresh.untouched()?;
    match status {
        0 => {
            let binary = fresh.folder().join(BINARY);
            Ok((fresh, binary))
        }
        _ => Err(format!(
            "{}: the build failed: {}",
            program.file,
            String::from_utf8_lossy(&stderr)
        )),
    }
}

fn shows_a_command(label: &str, program: &Program) -> Option<Vec<String>> {
    match (label, &program.command) {
        (REFUSED, Some(words)) => Some(words.clone()),
        (REFUSED, None) => Some(vec!["check".to_owned(), program.file.clone()]),
        (_, Some(words)) if SHOWING_COMMANDS.contains(&words[0].as_str()) => Some(words.clone()),
        _ => None,
    }
}

fn ran(label: &str, program: &Program) -> Result<Vec<(How, Outcome)>, String> {
    let mut found = Vec::new();
    if let Some(words) = shows_a_command(label, program) {
        found.push((
            How::Command(words.clone()),
            executed(program, &words, None)?,
        ));
    }
    if label == RUN {
        let mut words = vec!["run".to_owned(), program.file.clone()];
        words.extend(program.args.iter().cloned());
        found.push((How::Run, executed(program, &words, None)?));
        let (_kept, binary) = built(program)?;
        found.push((How::Built, executed(program, &[], Some(&binary))?));
    }
    Ok(found)
}

fn shown(program: &Program, with_source: bool) -> Outcome {
    let mut files: BTreeMap<String, Vec<u8>> = program
        .files
        .iter()
        .map(|(name, value)| (name.clone(), value.as_bytes().to_vec()))
        .collect();
    if with_source {
        files.insert(program.file.clone(), program.text.as_bytes().to_vec());
    }
    for (name, value) in &program.after {
        files.insert(name.clone(), value.as_bytes().to_vec());
    }
    Outcome {
        stdout: program.stdout.as_bytes().to_vec(),
        stderr: program.stderr.as_bytes().to_vec(),
        status: program.status,
        files,
    }
}

fn mismatches(place: &str, how: &How, got: &Outcome, want: &Outcome) -> Vec<String> {
    let mut found = Vec::new();
    let pairs = [
        ("stdout", &got.stdout, &want.stdout),
        ("stderr", &got.stderr, &want.stderr),
    ];
    for (what, got, want) in pairs {
        if got != want {
            found.push(format!(
                "{place}: {how:?} gave {what} {:?}, expected {:?}",
                String::from_utf8_lossy(got),
                String::from_utf8_lossy(want)
            ));
        }
    }
    if got.status != want.status {
        found.push(format!(
            "{place}: {how:?} exited {}, expected {}",
            got.status, want.status
        ));
    }
    if got.files != want.files {
        found.push(format!(
            "{place}: {how:?} left {:?}, expected {:?}",
            got.files.keys().collect::<Vec<_>>(),
            want.files.keys().collect::<Vec<_>>()
        ));
    }
    found
}

fn command_example_run(program: &Program) -> Option<Program> {
    if !program.args.is_empty() || !program.stdin.is_empty() || !program.files.is_empty() {
        return None;
    }
    let stdout = match program.text.as_str() {
        "Start the total at 0.\n\
         For each number from 1 to 10:\n\
         1. Add the number to the total.\n\
         Say the total.\n" => "55\n",
        "Let the apples be 3.\n\
         Let the pears be 5.\n\
         Let the plums be 4.\n\
         Start the total at 0.\n\
         Add the apples to the total.\n\
         Add the pears to the total.\n\
         Add the plums to the total.\n\
         Say the total.\n" => "12\n",
        "Let the score be 50.\n\
         If the score is at least 50, say \"pass\". Otherwise, say \"fail\".\n" => "pass\n",
        "For each n from 1 to 3, say n.\n" => "1\n2\n3\n",
        "For each n from 3 to 1, say \"never\".\nSay \"done\".\n" => "done\n",
        _ => return None,
    };
    Some(Program {
        file: program.file.clone(),
        text: program.text.clone(),
        stdout: stdout.to_owned(),
        ..Program::default()
    })
}

fn run_problems(
    place: &str,
    label: &str,
    program: &Program,
    outcomes: &[(How, Outcome)],
) -> Vec<String> {
    let expected = if label == RUN && shows_a_command(label, program).is_some() {
        let Some(run) = command_example_run(program) else {
            return vec![format!(
                "{place}: missing runtime expectation for command example"
            )];
        };
        Some(run)
    } else {
        None
    };
    let runtime = expected.as_ref().unwrap_or(program);
    let mut found = Vec::new();
    for (how, got) in outcomes {
        let want = match how {
            How::Command(_) => shown(program, true),
            How::Run => shown(runtime, true),
            How::Built => shown(runtime, false),
        };
        found.extend(mismatches(place, how, got, &want));
    }
    found
}

fn kit_blocks(root: &Path) -> Vec<(String, Block)> {
    [LLMS, SKILL]
        .iter()
        .flat_map(|path| {
            blocks(&read(root, path))
                .unwrap_or_else(|fault| panic!("{path}: {fault:?}"))
                .into_iter()
                .map(move |block| (path.to_string(), block))
        })
        .collect()
}

fn kit_programs(root: &Path, label: &str) -> Vec<(String, Program)> {
    kit_blocks(root)
        .into_iter()
        .filter(|(_, block)| block.label == label)
        .map(|(path, block)| {
            let program = program_of(&block).unwrap_or_else(|fault| panic!("{path}: {fault:?}"));
            (format!("{path}:{}", block.line), program)
        })
        .collect()
}

fn checked(root: &Path, label: &str) -> (usize, usize, Vec<String>) {
    let programs = kit_programs(root, label);
    let mut memo: BTreeMap<String, Vec<(How, Outcome)>> = BTreeMap::new();
    let mut problems = Vec::new();
    for (place, program) in &programs {
        let key = format!(
            "{:?}",
            (
                &program.file,
                &program.text,
                &program.command,
                &program.args,
                &program.stdin,
                &program.files
            )
        );
        if !memo.contains_key(&key) {
            match ran(label, program) {
                Ok(outcomes) => {
                    memo.insert(key.clone(), outcomes);
                }
                Err(why) => {
                    problems.push(format!("{place}: {why}"));
                    continue;
                }
            }
        }
        problems.extend(run_problems(place, label, program, &memo[&key]));
    }
    (programs.len(), memo.len(), problems)
}

fn block(label: &str, body: &str) -> Block {
    Block {
        line: 1,
        label: label.to_owned(),
        body: body.to_owned(),
    }
}

#[test]
fn llms_txt_is_what_its_sources_and_the_built_command_give() {
    let root = repo_root();
    let made = llms(&root);
    let kept = fs::read(root.join(LLMS)).expect("llms.txt is readable");
    if kept != made.as_bytes() {
        let kept = String::from_utf8_lossy(&kept);
        let first = kept
            .split('\n')
            .zip(made.split('\n'))
            .position(|(kept, made)| kept != made)
            .map_or_else(
                || "its length".to_owned(),
                |line| format!("line {}", line + 1),
            );
        panic!("{LLMS} differs from what `just agent-kit` makes, first at {first}");
    }
}

#[test]
fn the_sources_are_the_spec_the_english_chapters_and_one_refusal_per_code() {
    let root = repo_root();
    assert_eq!(strays(&root, &listed(&root)), Vec::<Stray>::new());
    assert_eq!(
        english_chapters(&root),
        [
            format!("{GUIDE}01-a-first-program.md"),
            format!("{GUIDE}02-building-a-binary.md"),
            format!("{GUIDE}03-values-and-names.md"),
            format!("{GUIDE}04-if-and-otherwise.md"),
            format!("{GUIDE}05-loops.md")
        ]
    );
}

#[test]
fn a_source_list_that_strays_is_refused() {
    let root = repo_root();
    let good = listed(&root);
    let chapters = english_chapters(&root);
    let without: Vec<String> = good
        .iter()
        .filter(|path| **path != chapters[0])
        .cloned()
        .collect();
    assert!(strays(&root, &without).contains(&Stray::ChapterLeftOut(chapters[0].clone())));
    let strict = format!("{GUIDE}01-values-and-names.md");
    let mut with_strict = good.clone();
    with_strict.insert(1, strict.clone());
    assert!(strays(&root, &with_strict).contains(&Stray::NotAnEnglishChapter(strict)));
    let mut swapped = good.clone();
    swapped.swap(1, 2);
    assert_eq!(strays(&root, &swapped), vec![Stray::ChaptersOutOfOrder]);
    let gone = format!("{CASES}no-such-case.pap");
    let mut with_gone = good.clone();
    with_gone.push(gone.clone());
    let found = strays(&root, &with_gone);
    assert!(found.contains(&Stray::Missing(gone.clone())));
    assert!(found.contains(&Stray::NotARefusedCase(gone)));
    let accepted = format!("{CASES}e16-worked-program.pap");
    let mut with_accepted = good.clone();
    with_accepted.push(accepted.clone());
    assert_eq!(
        strays(&root, &with_accepted),
        vec![Stray::NotARefusedCase(accepted)]
    );
    for example in ["examples/word-count.papx", "examples/csv-total.papx"] {
        let mut with_example = good.clone();
        with_example.push(example.to_owned());
        assert!(strays(&root, &with_example).contains(&Stray::NotASource(example.to_owned())));
    }
    let last = good.last().expect("a refused case").clone();
    let code = case_code(&root, &last).expect("its code");
    let mut twice = good.clone();
    twice.push(last.clone());
    assert_eq!(strays(&root, &twice), vec![Stray::CodeTwice(code.clone())]);
    let without_case: Vec<String> = good.iter().filter(|path| **path != last).cloned().collect();
    assert_eq!(
        strays(&root, &without_case),
        vec![Stray::CodeWithoutCase(code)]
    );
    let mut codes_swapped = good.clone();
    let end = codes_swapped.len();
    codes_swapped.swap(end - 1, end - 2);
    assert_eq!(strays(&root, &codes_swapped), vec![Stray::CodesOutOfOrder]);
    let mut spec_later = good.clone();
    spec_later.swap(0, 1);
    let found = strays(&root, &spec_later);
    assert!(found.contains(&Stray::SpecNotFirst));
    assert!(found.contains(&Stray::PartsOutOfOrder));
}

#[test]
fn every_block_of_the_kit_is_labelled_run_refused_or_fragment() {
    let root = repo_root();
    for path in [LLMS, SKILL] {
        assert_eq!(label_faults(&read(&root, path)), Vec::new(), "{path}");
    }
}

#[test]
fn a_block_with_no_label_or_a_broken_part_is_refused() {
    assert_eq!(
        label_faults("```\nSay 1.\n```\n"),
        vec![Fault::Unlabelled(1)]
    );
    assert_eq!(
        label_faults("```pap\nSay 1.\n```\n"),
        vec![Fault::UnknownLabel(1, "pap".to_owned())]
    );
    assert_eq!(
        label_faults("~~~pap run\nSay 1.\n~~~\n"),
        vec![Fault::NotABacktickBlock(1)]
    );
    assert_eq!(
        label_faults("Text.\n\n    Say 1.\n"),
        vec![Fault::NotABacktickBlock(3)]
    );
    assert_eq!(label_faults("```pap fragment\nSay 1.\n```\n"), Vec::new());
    assert_eq!(
        label_faults("```pap run\n-- a.pap --\n"),
        vec![Fault::Unclosed(1)]
    );
    let whole = "-- program.pap --\nSay 1.\n-- stdout --\n1\n-- status --\n0\n";
    assert_eq!(
        program_of(&block(RUN, whole)).map(|program| program.stdout),
        Ok("1\n".to_owned())
    );
    for broken in [
        "Say 1.\n-- status --\n0\n",
        "-- program.pap --\nSay 1.\n-- stdout --\n1\n",
        "-- program.pap --\nSay 1.\n-- status --\n0\n-- stdout --\n1\n",
        "-- program.pap --\nSay 1.\n-- output --\n1\n-- status --\n0\n",
        "-- program.pap --\nSay 1.\n-- command --\npappaya fmt program.pap\n-- status --\n0\n",
        "-- ../program.pap --\nSay 1.\n-- status --\n0\n",
    ] {
        assert!(
            matches!(program_of(&block(RUN, broken)), Err(Fault::Malformed(1, _))),
            "{broken}"
        );
    }
    for collision in [
        "-- program.pap --\nSay 1.\n-- file program.pap --\nx\n-- status --\n0\n",
        "-- program.pap --\nSay 1.\n-- file a.txt --\nx\n-- file a.txt --\ny\n-- status --\n0\n",
        "-- program.pap --\nSay 1.\n-- file A.txt --\nx\n-- file-after a.txt --\ny\n-- status --\n0\n",
        &format!("-- program.pap --\nSay 1.\n-- file {BINARY} --\nx\n-- status --\n0\n"),
        "-- program.pap --\nSay 1.\n-- file ../a.txt --\nx\n-- status --\n0\n",
    ] {
        assert!(
            matches!(
                program_of(&block(RUN, collision)),
                Err(Fault::Collision(1, _))
            ),
            "{collision}"
        );
    }
    let refused_with_input = "-- program.pap --\nSay 1.\n-- stdin --\nx\n-- status --\n3\n";
    assert!(matches!(
        program_of(&block(REFUSED, refused_with_input)),
        Err(Fault::Malformed(1, _))
    ));
    let crlf = program_of(&block(
        RUN,
        "-- a.pap --\nSay 1.\n-- stdin --\nx\r\n-- status --\n0\n",
    ))
    .expect("a whole block");
    assert_eq!(crlf.stdin, "x\r\n");
    let program = program_of(&block(
        RUN,
        "-- a.pap --\nSay 1.\n-- stdout no-newline --\n1\n-- status --\n0\n",
    ))
    .expect("a whole block");
    assert_eq!(program.stdout, "1");
    assert_eq!(
        rendered(RUN, &program),
        format!(
            "{FENCE}{RUN}\n-- a.pap --\nSay 1.\n-- stdout no-newline --\n1\n-- status --\n0\n{FENCE}\n"
        )
    );
}

#[test]
fn a_run_that_could_reach_outside_its_folder_is_refused_before_it_starts() {
    let reaching = Program {
        file: "program.pap".to_owned(),
        text: "Read the file \"../secret.txt\" and call it the text.\nSay the text.\n".to_owned(),
        ..Program::default()
    };
    assert!(screened(&reaching).is_err());
    let words = vec!["run".to_owned(), reaching.file.clone()];
    assert!(executed(&reaching, &words, None).is_err());
    let fresh = Fresh::new();
    assert_eq!(fresh.untouched(), Ok(()));
    let around = fresh
        .folder()
        .parent()
        .expect("the folder around the run")
        .to_path_buf();
    fs::write(around.join("stray.txt"), "x").expect("a file outside the run");
    assert!(fresh.untouched().is_err());
    let changed = Fresh::new();
    let beside = changed
        .folder()
        .parent()
        .expect("the folder around the run")
        .join(SIBLING);
    fs::write(beside, "changed").expect("the file beside the run");
    assert!(changed.untouched().is_err());
}

#[test]
fn matching_wrong_runs_of_a_command_example_are_both_rejected() {
    let (place, mut program) = kit_programs(&repo_root(), RUN)
        .into_iter()
        .find(|(_, program)| shows_a_command(RUN, program).is_some())
        .expect("a check or explain example");
    let words = program.command.clone().expect("a command");
    let mut wrong = program.clone();
    wrong.stdout = "wrong result\n".to_owned();
    let outcomes = [
        (How::Command(words), shown(&program, true)),
        (How::Run, shown(&wrong, true)),
        (How::Built, shown(&wrong, false)),
    ];
    let problems = run_problems(&place, RUN, &program, &outcomes);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].contains("Run gave stdout"));
    assert!(problems[1].contains("Built gave stdout"));

    program.text = "Say 42.\n".to_owned();
    let missing = run_problems(&place, RUN, &program, &[]);
    assert_eq!(
        missing,
        [format!(
            "{place}: missing runtime expectation for command example"
        )]
    );
}

#[test]
fn every_run_block_gives_what_it_shows_under_run_and_as_a_built_program() {
    let (blocks, runs, problems) = checked(&repo_root(), RUN);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(
        runs < blocks,
        "byte-identical blocks share one run: {runs} runs for {blocks} blocks"
    );
}

#[test]
fn every_refused_block_is_refused_exactly_as_it_shows() {
    let (blocks, _, problems) = checked(&repo_root(), REFUSED);
    assert!(blocks > 0, "the kit shows no refused program");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn lookup_sections<'a>(skill: &'a str, heading: &str) -> &'a str {
    let (_, section) = skill
        .split_once(&format!("\n## {heading}\n"))
        .expect(heading);
    section.split("\n## ").next().expect(heading)
}

#[test]
fn the_skill_indexes_the_reference_outside_program_blocks() {
    use agent_kit_maker::{Piece, pieces};
    let root = repo_root();
    let reference = read(&root, LLMS);
    let skill = read(&root, SKILL);
    for text in [&reference, &skill] {
        for marker in ["(decision ", "(roadmap task "] {
            assert!(!text.contains(marker), "internal reference in agent kit");
        }
    }
    let index = lookup_sections(&skill, "Where to look in llms.txt");
    let size = format!("{} bytes", reference.len());
    assert!(
        index
            .trim_start()
            .starts_with(&format!("The reference has {size}.")),
        "the skill should say {size}"
    );
    let headings: Vec<_> = pieces(&reference)
        .expect("reference blocks")
        .into_iter()
        .filter_map(|part| match part {
            Piece::Fenced(_) => None,
            Piece::Prose(line) => line.trim_end().strip_prefix("# ").map(str::to_owned),
        })
        .collect();
    assert_eq!(headings.first().map(String::as_str), Some("Pappaya"));
    let entries: Vec<_> = index
        .lines()
        .filter_map(|line| line.strip_prefix("- **")?.strip_suffix("**"))
        .collect();
    assert!(!entries.is_empty());
    assert_eq!(entries, headings[1..]);
}

#[test]
fn the_skill_stops_after_a_check_when_execution_is_unavailable() {
    let skill = read(&repo_root(), SKILL);
    let mut steps = lookup_sections(&skill, "How to work");
    for instruction in [
        "Keep every requested output, error, exit status and file change",
        "Never delete or soften a sentence",
        "Never hard-code an example answer",
        "hide a failure with `Work out the outcome of`",
        "Never use `--allow-other-rustc`",
        "Use the requested file name",
        "`pappaya check program.pap`",
        "check again",
        "In a check-only environment",
        "stop as soon as the check passes",
        "Keep the accepted file unchanged",
        "Skip `explain`, `run` and `build`",
        "Report which commands were unavailable",
        "status 64",
        "Do not change the program to fix a tool restriction",
        "`pappaya explain program.pap`",
        "Compare its inputs, outputs, errors and file changes",
        "before executing",
        "fresh folder for each run",
        "`pappaya run program.pap`",
        "separate empty folder",
        "unused name",
        "distinct from the source, inputs and outputs",
        "`pappaya build program.pap -o NAME`",
        "same arguments and standard input",
        "Compare each run's output, error messages, exit status and file changes",
    ] {
        steps = steps.split_once(instruction).expect(instruction).1;
    }
}

fn shows_repair(habit: &str, program: &Program) -> bool {
    let (repair, status, result) = match habit {
        "Two values after `Say`" => ("followed by (the cups as text)", 0, "Cups of flour: 3\n6"),
        "A failure at the top level" => (
            "The program gives back nothing or failure of text.",
            1,
            "error: usage: greet NAME",
        ),
        "`failure with \"a\" followed by B`" => (
            "failure with (\"not a name: \" followed by the name)",
            1,
            "error: not a name: -x",
        ),
        "`the arguments` inside a procedure" => (
            "For each name in the arguments, greet using name.",
            0,
            "Hello, Ada\nHello, Bo",
        ),
        "One item per line after splitting" => (
            "is \"\", set the count to the count minus 1.",
            0,
            "Welcome, Ada\nWelcome, Bo",
        ),
        "`If it is success`" => (
            "If it is success with anything",
            0,
            "The guest list is ready.",
        ),
        "`failure with missing with anything`" => (
            "Depending on problem:\n2.1.1. If it is missing with anything",
            1,
            "error: there is no guests.txt",
        ),
        "A new step number for `Otherwise` after `If`" => (
            "1. If number is 2, say \"two\".\n1. Otherwise, say \"not two\".",
            0,
            "not two\ntwo\nnot two",
        ),
        "`the least price`" => ("Let the lowest price be 3.", 0, "3"),
        "A numbered line copied over with a fix" => (
            "1. Say \"Box \" followed by number as text.",
            0,
            "Box 1\nBox 2",
        ),
        _ => panic!("no repair test for {habit}"),
    };
    let stream = if status == 0 {
        &program.stdout
    } else {
        &program.stderr
    };
    program.status == status && program.text.contains(repair) && stream == &format!("{result}\n")
}

#[test]
fn every_habit_points_to_a_working_program() {
    let skill = read(&repo_root(), SKILL);
    let table = lookup_sections(&skill, "Before your first check");
    let mut rows = table.trim().lines().map(|line| {
        let cells: Vec<_> = line
            .trim()
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        let [habit, advice, example]: [&str; 3] = cells.try_into().expect(line);
        assert!(!habit.is_empty() && !advice.is_empty(), "{line}");
        [habit, advice, example]
    });
    assert_eq!(
        rows.next(),
        Some(["If you wrote this", "What to try", "Tested example"])
    );
    assert!(
        rows.next()
            .expect("table separator")
            .iter()
            .all(|bar| bar.len() >= 3 && bar.chars().all(|c| c == '-'))
    );
    let mut habits = std::collections::BTreeSet::new();
    for [habit, _, row] in rows {
        assert!(habits.insert(habit), "{row}");
        let (label, link) = row.rsplit_once("](#").expect(row);
        assert!(label.starts_with('[') && label.len() > 1, "{row}");
        let target = link.strip_suffix(')').expect(row);
        let section = skill
            .split("\n### ")
            .skip(1)
            .find(|section| {
                let title = section.lines().next().expect("example title");
                title.replace('\'', "").replace(' ', "-").to_lowercase() == target
            })
            .expect(row);
        let examples = blocks(section).expect("example blocks");
        assert!(
            examples
                .iter()
                .filter(|block| block.label == RUN)
                .map(|block| program_of(block).expect("working program"))
                .any(|program| shows_repair(habit, &program)),
            "{habit} needs a working repair at {row}"
        );
    }
    assert!(habits.len() >= 10, "missing a first-draft reminder");
}

#[test]
fn applying_the_second_refusals_fix_keeps_the_step_number() {
    let skill = read(&repo_root(), SKILL);
    let section = skill
        .split_once("\n### Repairing a numbered step\n")
        .expect("numbered example")
        .1
        .split("\n### ")
        .next()
        .expect("example end");
    let examples = blocks(section).expect("numbered blocks");
    let [form, kind, fixed] = examples.as_slice() else {
        panic!("expected two refusals and a working example");
    };
    assert_eq!(
        [
            form.label.as_str(),
            kind.label.as_str(),
            fixed.label.as_str()
        ],
        [REFUSED, REFUSED, RUN]
    );
    let first = program_of(form).expect("form");
    let second = program_of(kind).expect("kind");
    let last = program_of(fixed).expect("fixed");
    assert!(first.stderr.starts_with("G0003 "));
    assert!(second.stderr.starts_with("G0009 "));
    let fix = second
        .stderr
        .lines()
        .find_map(|line| line.strip_prefix("  = fix: "))
        .expect("sentence from the hint");
    let (before, _) = second.text.split_once("\n1. ").expect("numbered sentence");
    assert_eq!(last.text, format!("{before}\n1. {fix}\n"));
}

#[test]
fn every_command_the_skill_names_has_help() {
    let root = repo_root();
    let named = Regex::new(r"`pappaya ([a-z]+)").expect("a regex");
    let commands: BTreeSet<String> = named
        .captures_iter(&read(&root, SKILL))
        .map(|found| found[1].to_owned())
        .collect();
    assert_eq!(
        commands,
        SKILL_COMMANDS.iter().map(|c| c.to_string()).collect()
    );
    let fresh = Fresh::new();
    for command in commands {
        let mut pappaya = command::pappaya();
        pappaya.arg(&command).arg("--help");
        assert_eq!(
            finished(pappaya, "", fresh.folder()).2,
            0,
            "pappaya {command} --help"
        );
    }
}

#[test]
fn no_program_of_the_kit_is_a_program_of_the_examples_folder() {
    let root = repo_root();
    let examples: Vec<String> = fs::read_dir(root.join(EXAMPLES))
        .expect("the examples folder")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext == "pap" || ext == "papx")
        })
        .map(|path| {
            fs::read_to_string(path)
                .expect("an example")
                .trim()
                .to_owned()
        })
        .collect();
    assert!(!examples.is_empty(), "the examples folder holds programs");
    for (path, block) in kit_blocks(&root) {
        let shown = program_of(&block)
            .map(|program| program.text)
            .unwrap_or(block.body);
        assert!(
            !examples.contains(&shown.trim().to_owned()),
            "{path}:{}",
            block.line
        );
    }
}

#[test]
fn the_readme_states_the_settings_and_chapters_the_test_uses() {
    let readme = read(&repo_root(), KIT_README);
    for stated in [
        format!("`NO_COLOR=1` and `COLUMNS={COLUMNS}`"),
        format!("numbers {} to {}", CHAPTERS.start(), CHAPTERS.end()),
        format!("English chapter {} to {}", CHAPTERS.start(), CHAPTERS.end()),
        format!("when its status is {REFUSED_STATUS}"),
    ] {
        assert!(readme.contains(&stated), "the README does not say {stated}");
    }
}
