use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

use pappaya_cli::conformance::Workspace;
use pappaya_rust::build::CACHE_VARIABLE;
use pulldown_cmark::{CodeBlockKind, Event as Mark, Tag};
use regex::Regex;

use crate::guide_examples::{
    ENGLISH_FILE, Example, Language, all_examples, fence_problem, line_of, markdown_events,
    path_problem, plain_file_name,
};
use crate::{bounded, command};

pub const SOURCES: &str = "docs/agents/sources.txt";
pub const LLMS: &str = "docs/agents/llms.txt";
pub const SPEC: &str = "spec/english-v0.md";
pub const GUIDE: &str = "docs/guide/";
pub const GUIDE_README: &str = "docs/guide/README.md";
pub const CASES: &str = "spec/english-conformance/";
pub const CHAPTERS_HEADING: &str = "## Chapters";
pub const CHAPTERS: RangeInclusive<usize> = 1..=5;
pub const REFUSAL_CODES: &str = "## Refusal codes";
pub const FENCE: &str = "```";
pub const RUN: &str = "pap run";
pub const REFUSED: &str = "pap refused";
pub const FRAGMENT: &str = "pap fragment";
pub const BINARY: &str = "kit-program";
pub const COLUMNS: &str = "80";
pub const REFUSED_STATUS: i32 = 3;
pub const SIBLING: &str = "beside-the-run.txt";
const SIBLING_TEXT: &str = "a file beside the run's folder, which no run may touch\n";
const PARTS: [&str; 8] = [
    "command",
    "args",
    "stdin",
    "file",
    "stdout",
    "stderr",
    "file-after",
    "status",
];
const HEADER: &str = "# Pappaya

> Pappaya is a programming language written in exact English. A program is one `.pap` file or a folder of `.pap` files with `main.pap` as its entry point. The `pappaya` command checks, runs and builds programs by fixed rules, without AI.

This file is made by `just agent-kit` and never edited by hand. It holds the exact English chapter of the specification and the English chapters of the guide, as `docs/agents/sources.txt` lists them; then the help of the `pappaya` command and of each of its commands; then one refused program for each English refusal code, with exactly what `pappaya check` prints on it.

Relative links in the chapters refer to the original files in the source repository.

Every code block has one of these labels:

- `pap run`: a whole program that the check accepts, with what its run is given and what it gives. `pappaya run` and the built program both give exactly that. When the block names a `check` or `explain` command, it shows what that command prints instead, and `pappaya run` and the built program give the same as each other.
- `pap refused`: a whole program that the check refuses, with exactly what `pappaya check` prints on it, or the command the block names.
- `pap fragment`: text shown and never run: a sentence, part of a program, or strict code that the specification quotes.

A `pap run` or `pap refused` block is made of parts, each opened by a line `-- NAME --`. The first part is the program, under its file name. Then come, in order and only when there is something to give: `command`, the `pappaya` command the block shows, when it is not the plain run or check; `args`, one argument on each line; `stdin`, the standard input; `file NAME`, a file in the folder before the run; then `stdout`, `stderr`, `file-after NAME` for a file the run makes or changes, and `status`, the exit status. A part missing from a block is empty: no arguments, no input, nothing written. A part's text is its lines, each ending with a line end; ` no-newline` after a part's name means its text has no line end at the end. Where a guide page shows a program's run in blocks of its own, each of those blocks is replaced by its one line in a code span, or by the name of the part of the block above that holds it.
";

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Program {
    pub file: String,
    pub text: String,
    pub command: Option<Vec<String>>,
    pub args: Vec<String>,
    pub stdin: String,
    pub files: Vec<(String, String)>,
    pub stdout: String,
    pub stderr: String,
    pub after: Vec<(String, String)>,
    pub status: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub line: usize,
    pub label: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Prose(String),
    Fenced(Block),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fault {
    Unclosed(usize),
    NotABacktickBlock(usize),
    Unlabelled(usize),
    UnknownLabel(usize, String),
    Malformed(usize, String),
    Collision(usize, String),
    Unread(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stray {
    Missing(String),
    NotASource(String),
    SpecNotFirst,
    PartsOutOfOrder,
    ChapterLeftOut(String),
    NotAnEnglishChapter(String),
    ChaptersOutOfOrder,
    NotARefusedCase(String),
    CodeWithoutCase(String),
    CodeTwice(String),
    CodesOutOfOrder,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: i32,
    pub files: BTreeMap<String, Vec<u8>>,
}

pub fn read(root: &Path, path: &str) -> String {
    fs::read_to_string(root.join(path))
        .unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
}

pub fn listed(root: &Path) -> Vec<String> {
    read(root, SOURCES).lines().map(str::to_owned).collect()
}

pub fn pieces(document: &str) -> Result<Vec<Piece>, Fault> {
    let mut found = Vec::new();
    let mut open: Option<Block> = None;
    for (index, line) in document.split_inclusive('\n').enumerate() {
        let bare = line.strip_suffix('\n').unwrap_or(line);
        match open.as_mut() {
            Some(block) if bare == FENCE => {
                found.push(Piece::Fenced(block.clone()));
                open = None;
            }
            Some(block) => block.body.push_str(line),
            None => match bare.strip_prefix(FENCE) {
                Some(label) => {
                    open = Some(Block {
                        line: index + 1,
                        label: label.to_owned(),
                        body: String::new(),
                    })
                }
                None => found.push(Piece::Prose(line.to_owned())),
            },
        }
    }
    match open {
        Some(block) => Err(Fault::Unclosed(block.line)),
        None => Ok(found),
    }
}

pub fn blocks(document: &str) -> Result<Vec<Block>, Fault> {
    Ok(pieces(document)?
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Fenced(block) => Some(block),
            Piece::Prose(_) => None,
        })
        .collect())
}

fn part_name(line: &str) -> Option<&str> {
    line.strip_prefix("-- ")?.strip_suffix(" --")
}

fn rank(name: &str) -> Option<usize> {
    let first = name.split(' ').next().unwrap_or_default();
    PARTS.iter().position(|kind| *kind == first)
}

fn lines_of(body: &str) -> Vec<&str> {
    body.split_inclusive('\n')
        .map(|line| line.strip_suffix('\n').unwrap_or(line))
        .collect()
}

fn joined(lines: &[&str], no_newline: bool) -> String {
    let mut text = lines.join("\n");
    if !lines.is_empty() && !no_newline {
        text.push('\n');
    }
    text
}

fn command_shape(words: &[String], file: &str) -> bool {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["run" | "build" | "check" | "explain", named] | ["check", "--json", named] => {
            *named == file
        }
        ["build", named, "-o", output] => {
            *named == file && !output.is_empty() && !output.contains('/')
        }
        _ => false,
    }
}

pub fn program_of(block: &Block) -> Result<Program, Fault> {
    let wrong = |why: &str| Fault::Malformed(block.line, why.to_owned());
    let mut parts: Vec<(String, Vec<&str>)> = Vec::new();
    for line in lines_of(&block.body) {
        match part_name(line) {
            Some(name) => parts.push((name.to_owned(), Vec::new())),
            None => match parts.last_mut() {
                Some((_, lines)) => lines.push(line),
                None => return Err(wrong("a block's first line opens its program part")),
            },
        }
    }
    let mut program = Program::default();
    let mut highest = 0;
    let mut singles = Vec::new();
    let mut status = None;
    for (index, (name, lines)) in parts.iter().enumerate() {
        let (name, no_newline) = match name.strip_suffix(" no-newline") {
            Some(name) => (name, true),
            None => (name.as_str(), false),
        };
        if no_newline && lines.is_empty() {
            return Err(wrong("an empty part has no line end to leave out"));
        }
        let value = joined(lines, no_newline);
        if index == 0 {
            if !name.ends_with(".pap") || name.contains([' ', '/', '\\']) {
                return Err(wrong("the first part is the program, named NAME.pap"));
            }
            program.file = name.to_owned();
            program.text = value;
            continue;
        }
        let order = rank(name).ok_or_else(|| wrong("a part the format does not know"))?;
        let repeats = name.starts_with("file ") || name.starts_with("file-after ");
        if order < highest || (!repeats && singles.contains(&name)) {
            return Err(wrong("the parts are out of order or given twice"));
        }
        singles.push(name);
        highest = order;
        let whole_lines = !no_newline;
        match name.split_once(' ') {
            Some(("file", file)) => {
                fixture_name(block, &program, file, false)?;
                program.files.push((file.to_owned(), value));
            }
            Some(("file-after", file)) => {
                fixture_name(block, &program, file, true)?;
                program.after.push((file.to_owned(), value));
            }
            _ => match name {
                "command" if whole_lines && lines.len() == 1 => {
                    let words: Vec<String> = lines[0].split(' ').map(str::to_owned).collect();
                    match words.split_first() {
                        Some((first, rest))
                            if first == "pappaya" && command_shape(rest, &program.file) =>
                        {
                            program.command = Some(rest.to_vec())
                        }
                        _ => return Err(wrong("a command the format does not know")),
                    }
                }
                "args" if whole_lines => {
                    program.args = lines.iter().map(|l| l.to_string()).collect()
                }
                "stdin" => program.stdin = value,
                "stdout" => program.stdout = value,
                "stderr" => program.stderr = value,
                "status" if whole_lines => {
                    status = Some(
                        value
                            .trim_end()
                            .parse()
                            .map_err(|_| wrong("the status is one number"))?,
                    )
                }
                _ => return Err(wrong("a part the format does not know")),
            },
        }
    }
    program.status = status.ok_or_else(|| wrong("a block ends with its status"))?;
    if block.label == REFUSED
        && (!program.args.is_empty() || !program.stdin.is_empty() || !program.after.is_empty())
    {
        return Err(wrong(
            "a refused block is given no arguments or input and writes no file",
        ));
    }
    Ok(program)
}

fn fixture_name(block: &Block, program: &Program, name: &str, after: bool) -> Result<(), Fault> {
    let (same, other) = match after {
        true => (&program.after, &program.files),
        false => (&program.files, &program.after),
    };
    let output = program
        .command
        .as_ref()
        .and_then(|words| words.get(3))
        .map_or(BINARY, String::as_str);
    plain_file_name(name, &program.file, same, other)
        .map_err(|why| Fault::Collision(block.line, why))?;
    match [BINARY, output]
        .iter()
        .any(|taken| taken.eq_ignore_ascii_case(name))
    {
        true => Err(Fault::Collision(
            block.line,
            format!("`{name}` is the built program's name"),
        )),
        false => Ok(()),
    }
}

fn part(out: &mut String, name: &str, value: &str) {
    match value.strip_suffix('\n') {
        Some(lines) => out.push_str(&format!("-- {name} --\n{lines}\n")),
        None if value.is_empty() => out.push_str(&format!("-- {name} --\n")),
        None => out.push_str(&format!("-- {name} no-newline --\n{value}\n")),
    }
}

pub fn rendered(label: &str, program: &Program) -> String {
    let mut out = format!("{FENCE}{label}\n");
    part(&mut out, &program.file, &program.text);
    if let Some(words) = &program.command {
        part(
            &mut out,
            "command",
            &format!("pappaya {}\n", words.join(" ")),
        );
    }
    if !program.args.is_empty() {
        let lines: String = program.args.iter().map(|arg| format!("{arg}\n")).collect();
        part(&mut out, "args", &lines);
    }
    if !program.stdin.is_empty() {
        part(&mut out, "stdin", &program.stdin);
    }
    for (name, value) in &program.files {
        part(&mut out, &format!("file {name}"), value);
    }
    if !program.stdout.is_empty() {
        part(&mut out, "stdout", &program.stdout);
    }
    if !program.stderr.is_empty() {
        part(&mut out, "stderr", &program.stderr);
    }
    for (name, value) in &program.after {
        part(&mut out, &format!("file-after {name}"), value);
    }
    part(&mut out, "status", &format!("{}\n", program.status));
    out.push_str(FENCE);
    out.push('\n');
    out
}

pub fn label_faults(document: &str) -> Vec<Fault> {
    let mut faults = Vec::new();
    let read = match blocks(document) {
        Ok(read) => read,
        Err(fault) => return vec![fault],
    };
    let mut seen = Vec::new();
    for (event, range) in markdown_events(document) {
        let at = line_of(document, range.start);
        match event {
            Mark::Start(Tag::CodeBlock(CodeBlockKind::Indented)) => {
                faults.push(Fault::NotABacktickBlock(at))
            }
            Mark::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_))) => {
                match fence_problem(document, &range) {
                    Some(_) => faults.push(Fault::NotABacktickBlock(at)),
                    None => seen.push(at),
                }
            }
            _ => {}
        }
    }
    for block in &read {
        if !seen.contains(&block.line) {
            faults.push(Fault::Unread(block.line));
        }
        let fault = match block.label.as_str() {
            "" => Some(Fault::Unlabelled(block.line)),
            FRAGMENT => None,
            RUN | REFUSED => program_of(block).err(),
            other => Some(Fault::UnknownLabel(block.line, other.to_owned())),
        };
        faults.extend(fault);
    }
    faults
}

fn shared_cache() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache")
}

pub struct Fresh {
    inside: Workspace,
    outside: Workspace,
}

impl Fresh {
    pub fn new() -> Fresh {
        let outside = Workspace::create_in(&std::env::temp_dir()).expect("a folder around the run");
        fs::write(outside.folder().join(SIBLING), SIBLING_TEXT).expect("the file beside the run");
        let inside = Workspace::create_in(outside.folder()).expect("the run's folder");
        Fresh { inside, outside }
    }

    pub fn folder(&self) -> &Path {
        self.inside.folder()
    }

    pub fn untouched(&self) -> Result<(), String> {
        let around: Vec<PathBuf> = fs::read_dir(self.outside.folder())
            .map_err(|e| format!("cannot list the folder around the run: {e}"))?
            .map(|entry| entry.map(|entry| entry.path()).map_err(|e| e.to_string()))
            .collect::<Result<_, _>>()?;
        let sibling = self.outside.folder().join(SIBLING);
        if let Some(stray) = around
            .iter()
            .find(|path| **path != sibling && path.as_path() != self.inside.folder())
        {
            return Err(format!(
                "the run made {} outside its folder",
                stray.display()
            ));
        }
        match fs::read(&sibling) {
            Ok(bytes) if bytes == SIBLING_TEXT.as_bytes() => Ok(()),
            _ => Err(format!(
                "the run changed or removed {SIBLING} beside its folder"
            )),
        }
    }

    pub fn place(&self, name: &str, bytes: &[u8]) {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.folder().join(name))
            .unwrap_or_else(|e| panic!("cannot place {name}: {e}"));
        file.write_all(bytes).expect("a placed file is written");
    }

    fn files(&self) -> Result<BTreeMap<String, Vec<u8>>, String> {
        let mut found = BTreeMap::new();
        for entry in fs::read_dir(self.folder()).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !fs::symlink_metadata(entry.path())
                .map_err(|e| e.to_string())?
                .is_file()
            {
                return Err(format!("the run left {name}, which is not a plain file"));
            }
            found.insert(name, fs::read(entry.path()).map_err(|e| e.to_string())?);
        }
        Ok(found)
    }
}

pub fn screened(program: &Program) -> Result<(), String> {
    let example = Example {
        location: program.file.clone(),
        language: Language::English,
        program: program.text.clone(),
        args: Some(program.args.clone()),
        stdin: Some(program.stdin.clone()),
        files: program.files.clone(),
        ..Example::default()
    };
    path_problem(&example).map_or(Ok(()), Err)
}

pub fn finished(command: Command, stdin: &str, folder: &Path) -> (Vec<u8>, Vec<u8>, i32) {
    let mut command = prepared(command, folder);
    captured(bounded::started(&mut command), stdin)
}

fn prepared(mut command: Command, folder: &Path) -> Command {
    command
        .current_dir(folder)
        .env("NO_COLOR", "1")
        .env("COLUMNS", COLUMNS)
        .env(CACHE_VARIABLE, shared_cache())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn captured(mut child: std::process::Child, stdin: &str) -> (Vec<u8>, Vec<u8>, i32) {
    let mut input = child.stdin.take().expect("the child's standard input");
    let given = stdin.as_bytes().to_vec();
    let writer = thread::spawn(move || {
        let _ = input.write_all(&given);
    });
    let output = bounded::output(child);
    writer.join().expect("standard input is written");
    let status = output.status.code().expect("the run exits with a status");
    (output.stdout, output.stderr, status)
}

fn start_example(mut command: Command) -> Result<std::process::Child, String> {
    bounded::try_start(&mut command).map_err(|error| {
        let tool = Path::new(command.get_program())
            .file_name()
            .unwrap_or_default();
        let args = command.get_args().collect::<Vec<_>>();
        format!("cannot start {tool:?} with arguments {args:?}: {error}")
    })
}

#[test]
fn a_launch_failure_names_the_example_command_without_the_environment_or_workspace() {
    let fresh = Fresh::new();
    let mut missing = Command::new(fresh.folder().join("missing-program"));
    missing
        .args(["run", "two words.pap"])
        .env("FIXTURE", "hidden");
    let message = start_example(missing).unwrap_err();
    assert!(
        message.starts_with(
            r#"cannot start "missing-program" with arguments ["run", "two words.pap"]: "#
        ),
        "{message}"
    );
    assert!(!message.contains("hidden"));
    assert!(!message.contains(fresh.folder().to_str().unwrap()));
}

pub fn executed(
    program: &Program,
    words: &[String],
    binary: Option<&Path>,
) -> Result<Outcome, String> {
    screened(program)?;
    let fresh = Fresh::new();
    let command = match binary {
        Some(built) => {
            let copy = fresh.folder().join(BINARY);
            crate::runnable::copy(built, &copy)
                .map_err(|e| format!("cannot copy the built program: {e}"))?;
            let mut command = Command::new(copy);
            command.args(&program.args);
            command
        }
        None => {
            fresh.place(&program.file, program.text.as_bytes());
            let mut command = command::pappaya();
            command.args(words);
            command
        }
    };
    for (name, value) in &program.files {
        fresh.place(name, value.as_bytes());
    }
    let child = start_example(prepared(command, fresh.folder()))?;
    let (stdout, stderr, status) = captured(child, &program.stdin);
    let mut files = fresh.files()?;
    if files.remove(BINARY).is_some() && binary.is_none() {
        return Err(format!(
            "{}: the run made a file named {BINARY}",
            program.file
        ));
    }
    fresh.untouched()?;
    Ok(Outcome {
        stdout,
        stderr,
        status,
        files,
    })
}

fn captured_refusal(program: &Program) -> Program {
    let words = vec!["check".to_owned(), program.file.clone()];
    let outcome = executed(program, &words, None).unwrap_or_else(|why| panic!("{why}"));
    assert!(
        outcome.stdout.is_empty(),
        "{}: check wrote to standard output",
        program.file
    );
    assert_eq!(
        outcome.status, REFUSED_STATUS,
        "{}: check did not refuse it",
        program.file
    );
    Program {
        stderr: String::from_utf8(outcome.stderr).expect("a refusal is UTF-8"),
        status: REFUSED_STATUS,
        ..program.clone()
    }
}

fn tagged(lines: &[&str], tag: &str) -> Vec<String> {
    lines
        .iter()
        .filter_map(|line| line.strip_prefix(tag))
        .map(|rest| rest.strip_prefix(' ').unwrap_or(rest).to_owned())
        .collect()
}

fn named(lines: &[&str], tag: &str) -> Vec<(String, String)> {
    tagged(lines, tag)
        .into_iter()
        .map(|given| {
            let (name, text) = given.split_once(' ').unwrap_or((given.as_str(), ""));
            (name.to_owned(), text.replace("\\n", "\n"))
        })
        .collect()
}

fn stream(lines: &[&str], tag: &str) -> String {
    tagged(lines, tag)
        .iter()
        .map(|line| format!("{line}\n"))
        .collect()
}

fn case_program(root: &Path, expect: &Path) -> Option<Program> {
    let name = expect.file_stem()?.to_str()?;
    let text = fs::read_to_string(root.join(CASES).join(format!("{name}.pap"))).ok()?;
    let held = fs::read_to_string(expect).ok()?;
    let lines: Vec<&str> = held.lines().collect();
    let unsupported = ["gone:", "no line end:"];
    if !lines.contains(&"expect: accept")
        || unsupported
            .iter()
            .any(|tag| !tagged(&lines, tag).is_empty())
    {
        return None;
    }
    Some(Program {
        file: format!("{name}.pap"),
        text,
        command: None,
        args: tagged(&lines, "argument:"),
        stdin: stream(&lines, "input:"),
        files: named(&lines, "file:"),
        stdout: stream(&lines, "output:"),
        stderr: stream(&lines, "error:"),
        after: named(&lines, "written:"),
        status: tagged(&lines, "status:")
            .first()
            .map_or(Some(0), |status| status.parse().ok())?,
    })
}

fn accepted_cases(root: &Path) -> Vec<Program> {
    let mut expects: Vec<PathBuf> = fs::read_dir(root.join(CASES))
        .expect("the English cases")
        .map(|entry| entry.expect("a case").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "expect"))
        .collect();
    expects.sort();
    expects
        .iter()
        .filter_map(|expect| case_program(root, expect))
        .collect()
}

fn spec_part(text: &str, accepted: &[Program]) -> String {
    pieces(text)
        .unwrap_or_else(|fault| panic!("{SPEC}: {fault:?}"))
        .into_iter()
        .map(|piece| match piece {
            Piece::Prose(line) => line,
            Piece::Fenced(block) if block.label.is_empty() => {
                match accepted.iter().find(|program| program.text == block.body) {
                    Some(program) => rendered(RUN, program),
                    None => format!("{FENCE}{FRAGMENT}\n{}{FENCE}\n", block.body),
                }
            }
            Piece::Fenced(block) => {
                panic!("{SPEC}:{}: a block labelled `{}`", block.line, block.label)
            }
        })
        .collect()
}

fn replacement(block: &Block) -> String {
    let (kind, no_newline) = match block.label.strip_suffix(" no-newline") {
        Some(kind) => (kind, true),
        None => (block.label.as_str(), false),
    };
    let line = block.body.strip_suffix('\n').filter(|line| {
        !line.is_empty() && !line.contains(['\n', '\r', '`']) && line.trim() == *line
    });
    match line {
        Some(line) if kind == "command" || !no_newline => format!("`{line}`\n"),
        _ => format!("See `-- {kind} --` in the block above.\n"),
    }
}

fn example_program(example: &Example) -> (String, Program) {
    let refused = example.status == Some(REFUSED_STATUS);
    let plain = |words: &Vec<String>| {
        let shown: Vec<&str> = words.iter().map(String::as_str).collect();
        matches!(
            (refused, shown.as_slice()),
            (_, ["run", ENGLISH_FILE]) | (true, ["check", ENGLISH_FILE])
        )
    };
    let command = example.command.clone().filter(|words| !plain(words));
    let program = Program {
        file: ENGLISH_FILE.to_owned(),
        text: example.program.clone(),
        command,
        args: example.args.clone().unwrap_or_default(),
        stdin: example.stdin.clone().unwrap_or_default(),
        files: example.files.clone(),
        stdout: example.stdout.clone().unwrap_or_default(),
        stderr: example.stderr.clone().unwrap_or_default(),
        after: example.afterwards.clone(),
        status: example.status.expect("a checked example has a status"),
    };
    let label = match refused {
        true => REFUSED,
        false => RUN,
    };
    (label.to_owned(), program)
}

fn line_number(location: &str) -> usize {
    location
        .rsplit(':')
        .next()
        .and_then(|line| line.parse().ok())
        .unwrap_or_else(|| panic!("{location} names no line"))
}

fn guide_part(page: &str, text: &str, every: &[Example]) -> String {
    let shown: Vec<&Example> = every
        .iter()
        .filter(|example| example.location.starts_with(&format!("{page}:")))
        .collect();
    assert!(
        shown
            .iter()
            .all(|example| example.language == Language::English),
        "{page} is not an English page"
    );
    let pieces = pieces(text).unwrap_or_else(|fault| panic!("{page}: {fault:?}"));
    pieces
        .iter()
        .map(|piece| match piece {
            Piece::Prose(line) => line.clone(),
            Piece::Fenced(block) => {
                let owner = shown
                    .iter()
                    .find(|example| line_number(&example.location) == block.line);
                let member = shown.iter().any(|example| {
                    example
                        .blocks
                        .values()
                        .any(|at| line_number(at) == block.line)
                });
                match (owner, member) {
                    (Some(example), _) => {
                        let (label, program) = example_program(example);
                        assert!(
                            screened(&program).is_ok(),
                            "{page}:{}: {:?}",
                            block.line,
                            screened(&program)
                        );
                        rendered(&label, &program)
                    }
                    (None, true) => replacement(block),
                    (None, false) => panic!(
                        "{page}:{}: a block the guide's reader did not read",
                        block.line
                    ),
                }
            }
        })
        .collect()
}

pub fn help_texts() -> Vec<(String, String)> {
    let fresh = Fresh::new();
    let help = |words: &[String]| -> String {
        let mut pappaya = command::pappaya();
        pappaya.args(words);
        let (stdout, stderr, status) = finished(pappaya, "", fresh.folder());
        assert_eq!(status, 0, "pappaya {words:?}");
        assert!(
            stderr.is_empty(),
            "pappaya {words:?} wrote to standard error"
        );
        String::from_utf8(stdout).expect("help is UTF-8")
    };
    let asked =
        |words: Vec<&str>| -> Vec<String> { words.into_iter().map(str::to_owned).collect() };
    let top = help(&asked(vec!["--help"]));
    let mut texts = vec![("pappaya --help".to_owned(), top.clone())];
    for command in commands_listed(&top) {
        let words = match command.as_str() {
            "help" => asked(vec!["help", "help"]),
            other => asked(vec![other, "--help"]),
        };
        texts.push((format!("pappaya {}", words.join(" ")), help(&words)));
    }
    fresh.untouched().unwrap_or_else(|why| panic!("{why}"));
    texts
}

pub fn commands_listed(help: &str) -> Vec<String> {
    help.lines()
        .skip_while(|line| *line != "Commands:")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

pub fn refusal_codes(spec: &str) -> Vec<(String, String, String)> {
    let row = Regex::new(r"^\| (G\d{4}) \| (E\d+) \| (.+) \|$").expect("a regex");
    spec.lines()
        .skip_while(|line| *line != REFUSAL_CODES)
        .filter_map(|line| row.captures(line))
        .map(|found| {
            (
                found[1].to_owned(),
                found[2].to_owned(),
                found[3].to_owned(),
            )
        })
        .collect()
}

pub fn case_code(root: &Path, path: &str) -> Option<String> {
    let name = path.strip_prefix(CASES)?.strip_suffix(".pap")?;
    if name.contains('/') || !root.join(path).is_file() {
        return None;
    }
    let expect = fs::read_to_string(root.join(CASES).join(format!("{name}.expect"))).ok()?;
    if !expect.lines().any(|line| line == "expect: refuse") {
        return None;
    }
    expect
        .lines()
        .find_map(|line| line.strip_prefix("diagnostic: "))
        .and_then(|diagnostic| diagnostic.split(' ').next())
        .filter(|code| code.starts_with('G'))
        .map(str::to_owned)
}

pub fn english_chapters(root: &Path) -> Vec<String> {
    let line = Regex::new(r"^(\d+)\. \[[^\]]*\]\(([^)]+\.md)\)$").expect("a regex");
    read(root, GUIDE_README)
        .lines()
        .skip_while(|text| *text != CHAPTERS_HEADING)
        .skip_while(|text| !line.is_match(text))
        .map_while(|text| line.captures(text))
        .filter(|found| {
            found[1]
                .parse()
                .is_ok_and(|number| CHAPTERS.contains(&number))
        })
        .map(|found| format!("{GUIDE}{}", &found[2]))
        .collect()
}

pub fn strays(root: &Path, listed: &[String]) -> Vec<Stray> {
    let mut found = Vec::new();
    for path in listed {
        if !root.join(path).is_file() {
            found.push(Stray::Missing(path.clone()));
        }
    }
    let place = |path: &String| match path {
        p if p == SPEC => 0,
        p if p.starts_with(GUIDE) => 1,
        p if p.starts_with(CASES) => 2,
        _ => 3,
    };
    for path in listed.iter().filter(|path| place(path) == 3) {
        found.push(Stray::NotASource(path.clone()));
    }
    if listed.first().map(String::as_str) != Some(SPEC)
        || listed.iter().filter(|p| *p == SPEC).count() != 1
    {
        found.push(Stray::SpecNotFirst);
    }
    if listed
        .windows(2)
        .any(|pair| place(&pair[0]) > place(&pair[1]))
    {
        found.push(Stray::PartsOutOfOrder);
    }
    let chapters = english_chapters(root);
    let named: Vec<&String> = listed.iter().filter(|path| place(path) == 1).collect();
    for chapter in &chapters {
        if !named.contains(&chapter) {
            found.push(Stray::ChapterLeftOut(chapter.clone()));
        }
    }
    for path in &named {
        if !chapters.contains(path) {
            found.push(Stray::NotAnEnglishChapter((*path).clone()));
        }
    }
    let kept: Vec<&String> = named
        .iter()
        .copied()
        .filter(|path| chapters.contains(path))
        .collect();
    let wanted: Vec<&String> = chapters
        .iter()
        .filter(|path| named.contains(path))
        .collect();
    if kept != wanted {
        found.push(Stray::ChaptersOutOfOrder);
    }
    let mut codes = Vec::new();
    for path in listed.iter().filter(|path| place(path) == 2) {
        match case_code(root, path) {
            Some(code) => codes.push(code),
            None => found.push(Stray::NotARefusedCase(path.clone())),
        }
    }
    let table: Vec<String> = refusal_codes(&read(root, SPEC))
        .into_iter()
        .map(|row| row.0)
        .collect();
    for code in &table {
        match codes.iter().filter(|given| *given == code).count() {
            0 => found.push(Stray::CodeWithoutCase(code.clone())),
            1 => {}
            _ => found.push(Stray::CodeTwice(code.clone())),
        }
    }
    let mut ordered: Vec<&String> = Vec::new();
    for code in &codes {
        if table.contains(code) && !ordered.contains(&code) {
            ordered.push(code);
        }
    }
    let wanted: Vec<&String> = table.iter().filter(|code| codes.contains(code)).collect();
    if ordered != wanted {
        found.push(Stray::CodesOutOfOrder);
    }
    found
}

pub fn llms(root: &Path) -> String {
    let listed = listed(root);
    let problems = strays(root, &listed);
    assert!(problems.is_empty(), "{SOURCES}: {problems:?}");
    let accepted = accepted_cases(root);
    let every = all_examples();
    let mut out = HEADER.to_owned();
    for path in listed.iter().filter(|path| !path.starts_with(CASES)) {
        let source = read(root, path);
        out.push_str(&format!("\n---\n\nFrom `{path}`:\n\n"));
        out.push_str(&match path.as_str() {
            SPEC => spec_part(&source, &accepted),
            _ => guide_part(path, &source, &every),
        });
    }
    out.push_str("\n---\n\n# The `pappaya` command\n");
    for (command, help) in help_texts() {
        out.push_str(&format!("\n## `{command}`\n\n{help}"));
    }
    out.push_str("\n---\n\n# One refused program for each refusal code\n");
    let codes = refusal_codes(&read(root, SPEC));
    for path in listed.iter().filter(|path| path.starts_with(CASES)) {
        let code = case_code(root, path).expect("a refused case");
        let (_, rule, meaning) = codes
            .iter()
            .find(|row| row.0 == code)
            .expect("a code of the table");
        let program = Program {
            file: path.trim_start_matches(CASES).to_owned(),
            text: read(root, path),
            ..Program::default()
        };
        out.push_str(&format!(
            "\n## {code} ({rule}): {meaning}\n\nFrom `{path}`:\n\n"
        ));
        out.push_str(&rendered(REFUSED, &captured_refusal(&program)));
    }
    let faults = label_faults(&out);
    assert!(
        faults.is_empty(),
        "the made llms.txt has broken blocks: {faults:?}"
    );
    out
}
