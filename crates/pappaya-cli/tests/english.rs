mod command;
mod common;
mod english_cases;
#[cfg(unix)]
mod executable;
mod feed;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{Scratch, text};
use english_cases::{Case, EnglishSource, STRICT_FILE, cases, cases_dir};
use pappaya_cli::commands::{EXIT_UNREADABLE, EXIT_USAGE};
use pappaya_cli::english::run_english;
use pappaya_english::{FolderProblem, english_file_names};
use pappaya_fixtures::boundaries::programs as boundary_programs;
use pappaya_interp::{MemoryHost, Stream};
use pappaya_rust::build::{
    ALLOW_OTHER_RUSTC, CACHE_VARIABLE, EDITION, LINT_CAP, PINNED_RELEASE, PROGRAM_LINTS,
    RUSTC_OUTPUT_FILE, Rustc, Toolchain, quiet_rustc, runtime_library,
};
use pappaya_rust::map::SourceMap;
use pappaya_rust::runtime::CRATE_NAME;
use pappaya_rust::{PROGRAM_CRATE, PROGRAM_FILE, SHIM_FILE};

fn place_program(case: &Case, scratch: &Scratch) -> String {
    let dir = &case.dir;
    match case.english_source() {
        EnglishSource::File => {
            let pap = format!("{}.pap", case.name);
            fs::copy(dir.join(&pap), scratch.dir().join(&pap)).expect("copied program");
            pap
        }
        EnglishSource::Folder => {
            let name = case.name.clone();
            let target = scratch.dir().join(&name);
            fs::create_dir_all(&target).expect("program folder");
            for entry in fs::read_dir(dir.join(&name)).expect("case folder") {
                let entry_path = entry.expect("entry").path();
                if entry_path.extension().is_some_and(|ext| ext == "pap") {
                    fs::copy(
                        &entry_path,
                        target.join(entry_path.file_name().expect("name")),
                    )
                    .expect("copied file");
                }
            }
            name
        }
        EnglishSource::Says => {
            let pap = format!("{}.pap", case.name);
            scratch.file(&pap, &(case.tagged("says:").join("\n") + "\n"));
            pap
        }
    }
}

fn place_files(case: &Case, scratch: &Scratch) {
    for (name, text) in case.named("file:") {
        scratch.file(&name, &text);
    }
}

fn files_left(case: &Case) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut left: BTreeMap<PathBuf, Vec<u8>> = case
        .named("file:")
        .into_iter()
        .chain(case.named("written:"))
        .map(|(name, text)| (PathBuf::from(name), text.into_bytes()))
        .collect();
    let given: Vec<String> = case
        .named("file:")
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    let written: Vec<String> = case
        .named("written:")
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    for gone in case.tagged("gone:") {
        assert!(
            given.contains(&gone) && !written.contains(&gone),
            "{}: `gone: {gone}` must name a `file:` file and no `written:` one",
            case.name
        );
        left.remove(Path::new(&gone));
    }
    left
}

const REFUSED: i32 = 3;
const DIAGNOSTICS_RULE: &str = "E15";
const SINGLE_FILE_ACCEPTED: usize = 205;
const SINGLE_FILE_REFUSED: usize = 375;
const FOLDERS_ACCEPTED: usize = 1;
const FOLDERS_REFUSED: usize = 3;
const STRICT_FIRST_ACCEPTED: usize = 92;

struct Outcome {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    status: i32,
    files: BTreeMap<PathBuf, Vec<u8>>,
}

fn shared_cache() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache")
}

fn files_in(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in fs::read_dir(&current).expect("a folder the run used") {
            let entry_path = entry.expect("an entry").path();
            if entry_path.is_dir() {
                pending.push(entry_path);
            } else {
                let name = entry_path.strip_prefix(folder).expect("inside the folder");
                found.insert(
                    name.to_path_buf(),
                    fs::read(&entry_path).expect("a file the run left"),
                );
            }
        }
    }
    found
}

fn ran(mut command: Command, folder: &Path, case: &Case) -> Outcome {
    let child = command
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the command starts");
    let out = feed::output(child, case.input().as_bytes());
    Outcome {
        stdout: out.stdout,
        stderr: out.stderr,
        status: out.status.code().unwrap_or(-1),
        files: files_in(folder),
    }
}

fn pappaya(command: &str, program: impl AsRef<OsStr>, cache: &Path) -> Command {
    let mut pappaya = command::pappaya();
    pappaya.env(CACHE_VARIABLE, cache).arg(command).arg(program);
    pappaya
}

fn running(program: impl AsRef<OsStr>, case: &Case) -> Command {
    let mut run = pappaya("run", program, &shared_cache());
    run.args(case.tagged("argument:"));
    run
}

fn in_parallel(cases: &[Case], failure: impl Fn(&Case) -> Option<String> + Sync) -> Vec<String> {
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Some(found) = failure(case) {
                        failures.lock().expect("the failures").push(found);
                    }
                }
            });
        }
    });
    let mut failures = failures.into_inner().expect("the failures");
    failures.sort();
    failures
}

fn binary_of(case: &Case, program: &str) -> PathBuf {
    let program = Path::new(program);
    let (folder, name) = match case.english_source() {
        EnglishSource::Folder => (program, program.as_os_str()),
        EnglishSource::File | EnglishSource::Says => {
            (Path::new(""), program.file_stem().expect("a program name"))
        }
    };
    let mut name = name.to_os_string();
    name.push(std::env::consts::EXE_SUFFIX);
    folder.join(name)
}

fn built_failure(case: &Case, program: &str, program_folder: &Scratch) -> Option<String> {
    let built = pappaya("build", program, &shared_cache())
        .current_dir(program_folder.dir())
        .output()
        .expect("pappaya build starts");
    if built.status.code() != Some(0) || !built.stdout.is_empty() || !built.stderr.is_empty() {
        return Some(format!(
            "{}: build exited with {:?}\n  stdout {:?}\n  stderr {:?}",
            case.name,
            built.status.code(),
            text(&built.stdout),
            text(&built.stderr)
        ));
    }
    let native_folder = Scratch::new();
    place_files(case, &native_folder);
    let binary = program_folder.dir().join(binary_of(case, program));
    let mut native = command::colourless(Command::new(binary));
    native.args(case.tagged("argument:"));
    let native = ran(native, native_folder.dir(), case);
    let want_err = case.stream_text("error:", "error");
    differs(
        case,
        "the built program",
        &native,
        &files_left(case),
        &want_err,
    )
}

fn accept_failure(case: &Case) -> Option<String> {
    let program_folder = Scratch::new();
    let program = place_program(case, &program_folder);
    let run_folder = Scratch::new();
    place_program(case, &run_folder);
    let mut left = files_in(run_folder.dir());
    left.extend(files_left(case));
    place_files(case, &run_folder);
    let run = ran(running(&program, case), run_folder.dir(), case);
    if let Some(failure) = differs(
        case,
        "the English",
        &run,
        &left,
        &case.stream_text("error:", "error"),
    ) {
        return Some(failure);
    }
    match case.english_source() {
        EnglishSource::File | EnglishSource::Folder => {
            built_failure(case, &program, &program_folder)
        }
        EnglishSource::Says => None,
    }
}

#[test]
fn long_lists_calls_and_kinds_explain_build_and_run() {
    for expect in boundary_programs() {
        let case = Case::load(&expect);
        assert!(case.accepted() && case.english_source() == EnglishSource::File);
        assert!(case.strict_program().is_some());
        for failure in [
            accept_failure,
            strict_run_failure,
            said_failure,
            unforbidden_failure,
            unwritten_names_failure,
        ] {
            if let Some(message) = failure(&case) {
                panic!("{message}");
            }
        }
    }
}

fn strict_run_failure(case: &Case) -> Option<String> {
    let strict = case.strict_program()?;
    let scratch = Scratch::new();
    scratch.file(STRICT_FILE, &strict);
    place_files(case, &scratch);
    let outcome = ran(running(STRICT_FILE, case), scratch.dir(), case);
    let mut left = files_left(case);
    left.insert(PathBuf::from(STRICT_FILE), strict.into_bytes());
    differs(
        case,
        "the strict program",
        &outcome,
        &left,
        &case.strict_error(),
    )
}

fn differs(
    case: &Case,
    what: &str,
    outcome: &Outcome,
    left: &BTreeMap<PathBuf, Vec<u8>>,
    want_err: &str,
) -> Option<String> {
    let want_status = case.status();
    let want_out = case.stream_text("output:", "output");
    let same = outcome.stdout == want_out.as_bytes() && outcome.stderr == want_err.as_bytes();
    if same && outcome.status == want_status && outcome.files != *left {
        return Some(format!(
            "{}: {what} left {:?}, want {:?}",
            case.name, outcome.files, left
        ));
    }
    (!same || outcome.status != want_status).then(|| {
        format!(
            "{}: {what} ran with status {}, want {want_status}\n  stdout {:?}\n  want   {want_out:?}\n  stderr {:?}\n  want   {want_err:?}",
            case.name,
            outcome.status,
            text(&outcome.stdout),
            text(&outcome.stderr)
        )
    })
}

fn on_standard_error(heading: &str) -> String {
    let core = heading.starts_with(['E', 'P']);
    match heading.split_once(" at ") {
        Some((_, place)) if core => format!("{DIAGNOSTICS_RULE} at {place}"),
        _ => heading.to_string(),
    }
}

fn expected_refusals(case: &Case) -> String {
    let mut want = String::new();
    let mut stop = String::new();
    for line in &case.lines {
        if let Some(heading) = line.strip_prefix("diagnostic: ") {
            if !want.is_empty() {
                want.push('\n');
            }
            want.push_str(&format!("{}\n", on_standard_error(heading)));
        } else if let Some(stopped) = line.strip_prefix("stop: ") {
            stop = format!("{stopped}\n");
        } else if let Some(message) = line.strip_prefix("message: ") {
            want.push_str(&format!("  {message}\n"));
        } else if let Some(shape) = line.strip_prefix("shape: ") {
            want.push_str(&format!("  = try: {shape}\n"));
        } else if let Some(reading) = line.strip_prefix("reading: ") {
            want.push_str(&format!("  = reading: {reading}\n"));
        } else if let Some(fix) = line.strip_prefix("fix: ") {
            want.push_str(&format!("  = fix: {fix}\n"));
        }
    }
    want.push('\n');
    want.push_str(&stop);
    want
}

fn refuse_failure(case: &Case, cache: &Path) -> Option<String> {
    let scratch = Scratch::new();
    let program = place_program(case, &scratch);
    let placed = files_in(scratch.dir());
    let want = expected_refusals(case);
    let commands: &[&str] = match case.english_source() {
        EnglishSource::File | EnglishSource::Folder => &["check", "run", "build", "explain"],
        EnglishSource::Says => &["check"],
    };
    commands.iter().find_map(|command| {
        let outcome = ran(pappaya(command, &program, cache), scratch.dir(), case);
        let Ok(stderr) = String::from_utf8(outcome.stderr) else {
            return Some(format!(
                "{}: {command} wrote bytes that are not UTF-8",
                case.name
            ));
        };
        let refused = stderr == want && outcome.status == REFUSED && outcome.stdout.is_empty();
        if !refused {
            return Some(format!(
                "{}: {command} gave status {}\n  got  {stderr:?}\n  want {want:?}",
                case.name, outcome.status
            ));
        }
        (outcome.files != placed).then(|| {
            format!(
                "{}: {command} left {:?}",
                case.name,
                outcome.files.keys().collect::<Vec<_>>()
            )
        })
    })
}

fn bucket(case: &Case) -> (bool, &'static str) {
    let source = match case.english_source() {
        EnglishSource::File => "single file",
        EnglishSource::Folder => "folder",
        EnglishSource::Says => "strict first",
    };
    (case.accepted(), source)
}

#[test]
fn the_cases_fall_into_buckets_of_the_sizes_the_build_tests_name() {
    let mut counted: BTreeMap<(bool, &str), usize> = BTreeMap::new();
    for case in cases() {
        *counted.entry(bucket(&case)).or_default() += 1;
    }
    assert_eq!(
        counted,
        BTreeMap::from([
            ((true, "single file"), SINGLE_FILE_ACCEPTED),
            ((false, "single file"), SINGLE_FILE_REFUSED),
            ((true, "folder"), FOLDERS_ACCEPTED),
            ((false, "folder"), FOLDERS_REFUSED),
            ((true, "strict first"), STRICT_FIRST_ACCEPTED),
        ])
    );
}

#[test]
fn every_accept_case_runs_as_stated_and_every_file_or_folder_one_builds_to_the_same() {
    let accepted: Vec<Case> = cases().into_iter().filter(Case::accepted).collect();
    let failures = in_parallel(&accepted, accept_failure);
    assert!(
        failures.is_empty(),
        "{}\n{} of {} accept cases run and build as stated",
        failures.join("\n"),
        accepted.len() - failures.len(),
        accepted.len()
    );
}

#[test]
fn the_strict_program_of_every_accept_case_written_in_english_runs_as_stated() {
    let accepted: Vec<Case> = cases()
        .into_iter()
        .filter(|case| {
            case.accepted()
                && case.strict_program().is_some()
                && !matches!(case.english_source(), EnglishSource::Says)
        })
        .collect();
    let failures = in_parallel(&accepted, strict_run_failure);
    assert!(
        failures.is_empty(),
        "{}\n{} of {} strict programs run as stated",
        failures.join("\n"),
        accepted.len() - failures.len(),
        accepted.len()
    );
}

const NO_UNSAFE_CODE: &str = "#![forbid(unsafe_code)]\n";
const EMITTED_RUST: &str = "emitted";
const UNSAFE_ADDED: &str = "pub fn unsafe_added_() {\n    unsafe {}\n}\n";
const UNSAFE_CODE_LINT: &str = "unsafe_code";
const JSON_DIAGNOSTICS: &str = "--error-format=json";

fn program_to_emit(case: &Case, scratch: &Scratch) -> String {
    match case.english_source() {
        EnglishSource::File | EnglishSource::Folder => place_program(case, scratch),
        EnglishSource::Says => {
            let papx = format!("{}.papx", case.name);
            let strict = case
                .strict_program()
                .expect("a case written in strict code first has its strict program");
            scratch.file(&papx, &strict);
            papx
        }
    }
}

fn emitted_rust(case: &Case, scratch: &Scratch) -> Result<PathBuf, String> {
    let program = program_to_emit(case, scratch);
    let built = pappaya("build", &program, &shared_cache())
        .current_dir(scratch.dir())
        .args(["--emit-rust", EMITTED_RUST, "-o", "built"])
        .output()
        .expect("pappaya build starts");
    match built.status.code() {
        Some(0) => Ok(scratch.dir().join(EMITTED_RUST)),
        status => Err(format!(
            "{}: build --emit-rust exited with {status:?}\n  stderr {:?}",
            case.name,
            text(&built.stderr)
        )),
    }
}

fn unforbidden_failure(case: &Case) -> Option<String> {
    let scratch = Scratch::new();
    let rust = match emitted_rust(case, &scratch) {
        Ok(rust) => rust,
        Err(failure) => return Some(failure),
    };
    let unforbidden: Vec<&str> = [PROGRAM_FILE, SHIM_FILE]
        .into_iter()
        .filter(|name| {
            !fs::read_to_string(rust.join(name))
                .expect("an emitted Rust file")
                .starts_with(NO_UNSAFE_CODE)
        })
        .collect();
    (!unforbidden.is_empty()).then(|| {
        format!(
            "{}: {unforbidden:?} do not start with {NO_UNSAFE_CODE:?}",
            case.name
        )
    })
}

#[test]
fn every_accepted_case_emits_rust_that_starts_by_forbidding_unsafe_code() {
    let accepted: Vec<Case> = cases().into_iter().filter(Case::accepted).collect();
    let mut counted: BTreeMap<&str, usize> = BTreeMap::new();
    for case in &accepted {
        *counted.entry(bucket(case).1).or_default() += 1;
    }
    assert_eq!(
        counted,
        BTreeMap::from([
            ("single file", SINGLE_FILE_ACCEPTED),
            ("folder", FOLDERS_ACCEPTED),
            ("strict first", STRICT_FIRST_ACCEPTED),
        ])
    );
    let failures = in_parallel(&accepted, unforbidden_failure);
    assert!(
        failures.is_empty(),
        "{}\n{} of {} accepted cases emit Rust that forbids unsafe code",
        failures.join("\n"),
        accepted.len() - failures.len(),
        accepted.len()
    );
}

fn compiled_as_the_program(
    toolchain: &Toolchain,
    runtime: &Path,
    source: &Path,
    extra: &[&str],
) -> Output {
    let mut dependency = OsString::from("dependency=");
    dependency.push(runtime);
    let mut runtime_extern = OsString::from(format!("{CRATE_NAME}="));
    runtime_extern.push(runtime.join(format!("lib{CRATE_NAME}.rlib")));
    quiet_rustc(toolchain.rustc_path().as_os_str())
        .args(["--edition", EDITION])
        .args(["--crate-type", "rlib", "--crate-name", PROGRAM_CRATE])
        .args(PROGRAM_LINTS)
        .arg(JSON_DIAGNOSTICS)
        .args(extra)
        .arg("-L")
        .arg(dependency)
        .arg("--extern")
        .arg(runtime_extern)
        .arg("-o")
        .arg(source.with_extension("rlib"))
        .arg(source)
        .output()
        .expect("the pinned rustc starts")
}

fn unsafe_code_levels(compiled: &Output) -> Vec<String> {
    text(&compiled.stderr)
        .lines()
        .map(|line| {
            serde_json::from_str::<serde_json::Value>(line)
                .unwrap_or_else(|error| panic!("{line:?} is not a JSON diagnostic: {error}"))
        })
        .filter(|diagnostic| diagnostic["code"]["code"] == UNSAFE_CODE_LINT)
        .map(|diagnostic| diagnostic["level"].as_str().unwrap_or_default().to_string())
        .collect()
}

#[test]
fn an_emitted_program_with_unsafe_code_added_is_refused_by_the_pinned_rustc() {
    let case = cases()
        .into_iter()
        .find(|case| case.accepted() && case.english_source() == EnglishSource::File)
        .expect("an accepted single-file case");
    let scratch = Scratch::new();
    let rust = emitted_rust(&case, &scratch).unwrap_or_else(|failure| panic!("{failure}"));
    let program = scratch.dir().join(format!("{}.pap", case.name));
    let toolchain =
        Toolchain::find(Rustc::Pinned, &program).expect("the pinned rustc the build runs");
    let runtime =
        runtime_library(&toolchain, &shared_cache()).expect("the runtime the build links");
    let emitted = fs::read_to_string(rust.join(PROGRAM_FILE)).expect("the emitted program");
    let as_emitted = scratch.file("as_emitted.rs", &emitted);
    let with_unsafe = scratch.file("with_unsafe.rs", &format!("{emitted}{UNSAFE_ADDED}"));
    for (source, extra, expected) in [
        (&as_emitted, &[][..], (Some(0), Vec::new())),
        (&with_unsafe, &[][..], (Some(1), vec!["error".to_string()])),
        (
            &with_unsafe,
            &LINT_CAP[..],
            (Some(0), vec!["warning".to_string()]),
        ),
    ] {
        let compiled = compiled_as_the_program(&toolchain, &runtime, source, extra);
        assert_eq!(
            (compiled.status.code(), unsafe_code_levels(&compiled)),
            expected,
            "{} {extra:?}\n{}",
            source.display(),
            text(&compiled.stderr)
        );
    }
}

#[test]
fn every_refuse_case_is_refused_alike_by_check_run_build_and_explain() {
    let refused: Vec<Case> = cases()
        .into_iter()
        .filter(|case| !case.accepted())
        .collect();
    let cache = Scratch::new();
    let failures = in_parallel(&refused, |case| refuse_failure(case, cache.dir()));
    assert!(
        failures.is_empty(),
        "{}\n{} of {} refuse cases are refused alike",
        failures.join("\n"),
        refused.len() - failures.len(),
        refused.len()
    );
    let entries: Vec<PathBuf> = fs::read_dir(cache.dir())
        .expect("the runtime cache")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    assert_eq!(
        entries,
        Vec::<PathBuf>::new(),
        "a refused build left an entry in the runtime cache"
    );
}

fn lines_of(lines: &[String]) -> String {
    lines.iter().map(|line| format!("{line}\n")).collect()
}

fn file_by_file(case: &Case) -> String {
    let mut files: Vec<(String, Vec<String>)> = Vec::new();
    for line in &case.lines {
        if let Some(name) = line.strip_prefix("says-file: ") {
            files.push((name.to_string(), Vec::new()));
        } else if let (Some(said), Some((_, lines))) =
            (line.strip_prefix("says: "), files.last_mut())
        {
            lines.push(said.to_string());
        }
    }
    files
        .iter()
        .map(|(name, lines)| format!("File: {name}\n{}", lines_of(lines)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn strict_first_said(case: &Case) -> String {
    let unmapped = case.tagged("unmapped:");
    match unmapped.is_empty() {
        true => lines_of(&case.tagged("says:")),
        false => lines_of(&unmapped),
    }
}

fn explained_program(case: &Case, scratch: &Scratch) -> (String, String) {
    match case.english_source() {
        EnglishSource::File => (
            place_program(case, scratch),
            lines_of(&case.tagged("says:")),
        ),
        EnglishSource::Folder => (place_program(case, scratch), file_by_file(case)),
        EnglishSource::Says => {
            let strict = case
                .strict_program()
                .expect("a case written in strict code");
            scratch.file(STRICT_FILE, &strict);
            (STRICT_FILE.to_string(), strict_first_said(case))
        }
    }
}

fn said_failure(case: &Case) -> Option<String> {
    let scratch = Scratch::new();
    let (program, said) = explained_program(case, &scratch);
    let placed = files_in(scratch.dir());
    let explained = ran(
        pappaya("explain", &program, &shared_cache()),
        scratch.dir(),
        case,
    );
    let fine = explained.status == 0
        && explained.stdout == said.as_bytes()
        && explained.stderr.is_empty()
        && explained.files == placed;
    (!fine).then(|| {
        format!(
            "{}: explain gave status {}\n--- wanted on standard output\n{said}--- got\n{}--- standard error\n{}",
            case.name,
            explained.status,
            text(&explained.stdout),
            text(&explained.stderr)
        )
    })
}

#[test]
fn every_accept_case_is_said_back_by_explain_as_its_says_lines_headings_and_files_included() {
    let accepted: Vec<Case> = cases().into_iter().filter(Case::accepted).collect();
    assert_eq!(
        accepted.len(),
        SINGLE_FILE_ACCEPTED + FOLDERS_ACCEPTED + STRICT_FIRST_ACCEPTED
    );
    let failures = in_parallel(&accepted, said_failure);
    assert!(
        failures.is_empty(),
        "{}\n{} of {} accept cases are said back as stated",
        failures.join("\n"),
        accepted.len() - failures.len(),
        accepted.len()
    );
}

const LAYOUT: &str =
    "Say 1.\nTo greet:\n1. Say \"hi\".\n\n# Empty\n\n# Later\nGreet.\nThe x is 3.\nSay the x.\n";
const LAYOUT_SAID: &str =
    "Say 1.\nTo greet:\n1. Say \"hi\".\n# Empty\n# Later\nGreet.\nThe x is 3.\nSay the x.\n";
const LAYOUT_IN_STRICT_ORDER: &str =
    "The x is 3.\nTo greet:\n1. Say \"hi\".\nSay 1.\nGreet.\nSay the x.\n";
const LAYOUT_STRICT: &str = "let X = 3;\nfunction greet(out_0: Stdout) {\n    print(out_0, \"hi\");\n}\nfunction main(out_0: Stdout) {\n    print(out_0, to_string(1));\n    greet(out_0);\n    print(out_0, to_string(X));\n}\n";
const FOLDER_SAID: &str = "File: main.pap\nSay the x.\n\nFile: \"\\\"q\\\".pap\"\nThe w is 4.\n\nFile: a.pap\n# Only a heading\n\nFile: b.pap\n# Constants\nThe x is 3.\n\nFile: empty.pap\n\nFile: \"line\\nend.pap\"\nThe y is 2.\n\nFile: line\u{240a}end.pap\nThe z is 3.\n";
const ASK_SPLIT_BY_A_HEADING: &str =
    "Say \"Age?\".\n\n# Reply\nRead a line and call it the reply.\nSay the reply.\n";
const ASK_SPLIT_BY_A_HEADING_SAID: &str =
    "Say \"Age?\".\n# Reply\nRead a line and call it the reply.\nSay the reply.\n";
const ASK_SPLIT_BY_A_DEFINITION: &str = "Say \"Age?\".\nTo greet:\n1. Say \"hi\".\nRead a line and call it the reply.\nGreet.\nSay the reply.\n";
const ASK_IN_ONE_CHAPTER: &str =
    "# Ask\nSay \"Age?\".\nRead a line and call it the reply.\nSay the reply.\n";
const ASK_IN_ONE_CHAPTER_SAID: &str =
    "# Ask\nAsk \"Age?\" and call the answer the reply.\nSay the reply.\n";
const ASK_IN_STRICT_ORDER: [&str; 2] = [
    "Ask \"Age?\" and call the answer the reply.",
    "Say the reply.",
];
const REFUSED_STRICT: [&str; 2] = [
    "function main() { let x: Int = \"a\"; }\n",
    "function main( {\n",
];

fn source(name: &str, text: &str) -> [pappaya_english::SourceFile; 1] {
    [pappaya_english::SourceFile {
        name: name.to_string(),
        text: text.to_string(),
    }]
}

#[test]
fn explain_keeps_a_files_order_and_every_chapter_heading_where_its_strict_code_does_not() {
    let scratch = Scratch::new();
    scratch.file("layout.pap", LAYOUT);
    scratch.file("layout.papx", LAYOUT_STRICT);
    assert_eq!(
        pappaya_in(&scratch, &["explain", "layout.pap"]),
        (LAYOUT_SAID.to_string(), String::new(), 0)
    );
    assert_eq!(
        pappaya_in(&scratch, &["explain", "layout.papx"]),
        (LAYOUT_IN_STRICT_ORDER.to_string(), String::new(), 0)
    );
    let written = said_back_to_itself_as(LAYOUT, LAYOUT_SAID);
    assert_eq!(
        pappaya_english::canonical(
            &pappaya_syntax::parse(LAYOUT_STRICT).expect("the strict code parses")
        ),
        written
    );
}

fn said_back_to_itself_as(written: &str, said: &str) -> String {
    let canonical = pappaya_english::canonical;
    let written = canonical(
        &pappaya_english::read(&source("written.pap", written)).expect("the program reads"),
    );
    let said_files = source("said.pap", said);
    let said_again: String = pappaya_english::check(&said_files)
        .expect("its say-back is accepted")
        .said_back()
        .iter()
        .map(|file| lines_of(&file.lines))
        .collect();
    assert_eq!(said_again, said);
    assert_eq!(
        canonical(&pappaya_english::read(&said_files).expect("its say-back reads")),
        written
    );
    written
}

#[test]
fn explain_joins_a_say_and_a_read_into_an_ask_only_with_no_heading_or_definition_between() {
    let scratch = Scratch::new();
    for (written, said) in [
        (ASK_SPLIT_BY_A_HEADING, ASK_SPLIT_BY_A_HEADING_SAID),
        (ASK_SPLIT_BY_A_DEFINITION, ASK_SPLIT_BY_A_DEFINITION),
        (ASK_IN_ONE_CHAPTER, ASK_IN_ONE_CHAPTER_SAID),
    ] {
        scratch.file("ask.pap", written);
        assert_eq!(
            pappaya_in(&scratch, &["explain", "ask.pap"]),
            (said.to_string(), String::new(), 0),
            "{written}"
        );
        said_back_to_itself_as(written, said);
    }
    assert_eq!(
        said_back_to_itself_as(ASK_SPLIT_BY_A_HEADING, ASK_SPLIT_BY_A_HEADING_SAID),
        said_back_to_itself_as(ASK_IN_ONE_CHAPTER, ASK_IN_ONE_CHAPTER_SAID)
    );
    let mapped = pappaya_english::read(&source("ask.pap", ASK_SPLIT_BY_A_HEADING))
        .expect("the program reads");
    assert_eq!(pappaya_english::say_back(&mapped), ASK_IN_STRICT_ORDER);
}

const DIVISIONS_ONLY_THE_CORE_TYPES: &str = "# Halves\nLet the d (number) be the negative of ((the item at position 0 in (an empty list)) divided by (the item at position 0 in (an empty list)) (the remainder is dropped)).\nLet the e (decimal) be the negative of ((the item at position 0 in (an empty list)) divided by (the item at position 0 in (an empty list))).\n";
const DIVISIONS_ONLY_THE_CORE_TYPES_SAID: &str = "# Halves\nLet the d (number) be the negative of (the item at position 0 in (an empty list) (counting from 0) divided by the item at position 0 in (an empty list) (counting from 0) (the remainder is dropped)).\nLet the e (decimal) be the negative of (the item at position 0 in (an empty list) (counting from 0) divided by the item at position 0 in (an empty list) (counting from 0)).\n";

#[test]
fn explain_says_the_remainder_note_by_the_kind_the_core_gives_each_division() {
    let scratch = Scratch::new();
    scratch.file("halves.pap", DIVISIONS_ONLY_THE_CORE_TYPES);
    assert_eq!(
        pappaya_in(&scratch, &["explain", "halves.pap"]),
        (
            DIVISIONS_ONLY_THE_CORE_TYPES_SAID.to_string(),
            String::new(),
            0
        )
    );
    said_back_to_itself_as(
        DIVISIONS_ONLY_THE_CORE_TYPES,
        DIVISIONS_ONLY_THE_CORE_TYPES_SAID,
    );
}

#[cfg(unix)]
#[test]
fn explain_says_a_folder_file_by_file_main_first_empty_files_included_each_name_on_one_line_and_told_apart()
 {
    let scratch = Scratch::new();
    scratch.file("program/main.pap", "Say the x.\n");
    scratch.file("program/empty.pap", "");
    scratch.file("program/b.pap", "# Constants\nThe x is 3.\n");
    scratch.file("program/a.pap", "# Only a heading\n");
    scratch.file("program/line\nend.pap", "The y is 2.\n");
    scratch.file("program/line\u{240a}end.pap", "The z is 3.\n");
    scratch.file("program/\"q\".pap", "The w is 4.\n");
    assert_eq!(
        pappaya_in(&scratch, &["explain", "program"]),
        (FOLDER_SAID.to_string(), String::new(), 0)
    );
}

fn balanced_value(operators: usize, leaf: &str, op: &str) -> String {
    if operators == 0 {
        return leaf.to_string();
    }
    let left = balanced_value(operators / 2, leaf, op);
    let right = balanced_value(operators - 1 - operators / 2, leaf, op);
    format!("({left} {op} {right})")
}

fn check_strict_explanation(body: &str, accepted: bool) {
    let scratch = Scratch::new();
    let code = format!("function main(out_0: Stdout) {{ {body} }}\n");
    scratch.file("strict.papx", &code);
    assert_eq!(
        pappaya_in(&scratch, &["check", "strict.papx"]),
        (String::new(), String::new(), 0)
    );
    assert_eq!(
        pappaya_in(&scratch, &["run", "strict.papx"]),
        ("ok\n".into(), String::new(), 0)
    );
    let (said, diagnostic, status) = pappaya_in(&scratch, &["explain", "strict.papx"]);
    if accepted {
        assert_eq!((&*diagnostic, status), ("", 0));
        let strict = pappaya_syntax::parse(&code).unwrap();
        let recovered = pappaya_english::read(&source("said.pap", &said)).unwrap();
        assert!(pappaya_english::same_program(&strict, &recovered));
        scratch.file("said.pap", &said);
        assert_eq!(
            pappaya_in(&scratch, &["check", "said.pap"]),
            (String::new(), String::new(), 0)
        );
        assert_eq!(
            pappaya_in(&scratch, &["explain", "said.pap"]),
            (said, String::new(), 0)
        );
    } else {
        assert_eq!(status, REFUSED, "{diagnostic}");
        assert!(said.is_empty());
        assert!(diagnostic.contains("strict.papx"), "{diagnostic}");
        assert!(
            diagnostic.contains("passed the strict check"),
            "{diagnostic}"
        );
        assert!(
            diagnostic.contains("line 1 of the generated English"),
            "{diagnostic}"
        );
        assert!(diagnostic.contains("G0010 (E15)"), "{diagnostic}");
        assert!(
            diagnostic.contains("more than 256 operators"),
            "{diagnostic}"
        );
    }
}

#[test]
fn strict_explanation_stops_at_the_readers_operator_limit_for_sums_and_conditions() {
    for operators in [256, 257, 299] {
        let sum = balanced_value(operators, "1", "+");
        let condition = balanced_value(operators, "true", "and");
        for body in [
            format!("let x = {sum}; if x > 0 {{ print(out_0, \"ok\"); }}"),
            format!("if {condition} {{ print(out_0, \"ok\"); }}"),
        ] {
            check_strict_explanation(&body, operators == 256);
        }
    }
}

#[test]
fn strict_explanation_keeps_the_operator_limit_local_to_each_value() {
    let a = balanced_value(128, "1", "+");
    let b = balanced_value(129, "1", "+");
    check_strict_explanation(
        &format!("let x = {a}; let y = {b}; if x < y {{ print(out_0, \"ok\"); }}"),
        true,
    );
}

#[test]
fn explain_reports_a_strict_program_the_parser_or_the_core_refuses_as_check_does() {
    for program in REFUSED_STRICT {
        let scratch = Scratch::new();
        scratch.file("refused.papx", program);
        let (checked_out, checked, checked_status) =
            pappaya_in(&scratch, &["check", "refused.papx"]);
        let explained = pappaya_in(&scratch, &["explain", "refused.papx"]);
        assert_eq!((checked_out.as_str(), checked_status), ("", REFUSED));
        assert_eq!(explained, (String::new(), checked, REFUSED), "{program}");
    }
}

#[test]
fn explain_cannot_read_a_missing_program_and_refuses_a_wrong_name_or_a_folder_with_no_main_file() {
    let scratch = Scratch::new();
    scratch.file("notes.txt", "Say 1.\n");
    scratch.file("no-main/helper.pap", "The x is 3.\n");
    for (words, wanted) in [
        (&["explain", "missing.pap"][..], EXIT_UNREADABLE),
        (&["explain", "missing.papx"][..], EXIT_UNREADABLE),
        (&["explain", "absent-folder"][..], EXIT_UNREADABLE),
        (&["explain", "notes.txt"][..], EXIT_USAGE),
        (&["explain", "no-main"][..], EXIT_USAGE),
        (&["explain"][..], EXIT_USAGE),
    ] {
        let (stdout, stderr, status) = pappaya_in(&scratch, words);
        assert_eq!(
            (stdout.as_str(), status),
            ("", i32::from(wanted)),
            "{words:?}"
        );
        assert!(!stderr.is_empty(), "{words:?}");
    }
}

#[test]
fn a_case_file_lands_only_inside_the_scratch_folder() {
    let scratch = Scratch::new();
    let outside = std::env::temp_dir().join("pappaya-outside-the-scratch-folder.txt");
    for name in [
        outside.to_string_lossy().into_owned(),
        "../escaped.txt".to_string(),
        "data/../../escaped.txt".to_string(),
        String::new(),
    ] {
        assert_eq!(scratch.inside(&name), None, "{name}");
    }
    assert_eq!(
        scratch.inside("data/notes.txt"),
        Some(scratch.dir().join("data/notes.txt"))
    );
    assert_eq!(
        scratch.inside("notes.txt"),
        Some(scratch.dir().join("notes.txt"))
    );
}

#[cfg(unix)]
#[test]
fn a_folder_names_its_english_files_exactly_or_says_why_not() {
    use std::ffi::{OsStr, OsString};
    use std::io;
    use std::os::unix::ffi::OsStrExt;
    let named = |names: &[&[u8]]| -> Vec<io::Result<OsString>> {
        names
            .iter()
            .map(|name| Ok(OsStr::from_bytes(name).to_os_string()))
            .collect()
    };
    assert_eq!(
        english_file_names(named(&[
            b"zebra.pap",
            b"notes.txt",
            b".#main.pap",
            b"main.pap",
            b"._main.pap",
            b"apple.pap",
            b".hidden.pap"
        ]))
        .expect("plain names"),
        vec!["main.pap", "apple.pap", "zebra.pap"]
    );
    assert!(matches!(
        english_file_names(named(&[b"main.pap", b"caf\xe9.pap"])),
        Err(FolderProblem::NotUtf8(name)) if name.as_bytes() == b"caf\xe9.pap"
    ));
    assert!(english_file_names(named(&[b"main.pap", b"caf\xe9.txt"])).is_ok());
    let mut broken = named(&[b"main.pap"]);
    broken.push(Err(io::Error::other(
        "the folder changed while it was read",
    )));
    assert!(matches!(
        english_file_names(broken),
        Err(FolderProblem::Unreadable(_))
    ));
    assert!(matches!(
        english_file_names(named(&[b"other.pap"])),
        Err(FolderProblem::NoMain)
    ));
}

fn pappaya_in(scratch: &Scratch, args: &[&str]) -> (String, String, i32) {
    let out = command::pappaya()
        .current_dir(scratch.dir())
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("pappaya runs");
    (
        text(&out.stdout),
        text(&out.stderr),
        out.status.code().unwrap_or(-1),
    )
}

#[cfg(unix)]
#[test]
fn a_folder_with_no_main_file_is_a_usage_error_and_hidden_files_and_folders_are_not_read() {
    let scratch = Scratch::new();
    scratch.file("lonely/other.pap", "Say \"x\".\n");
    let (_, stderr, status) = pappaya_in(&scratch, &["check", "lonely"]);
    assert_eq!(status, 64, "{stderr}");
    assert!(stderr.contains("main.pap"), "{stderr}");
    scratch.file("tidy/main.pap", "Say \"hi\".\n");
    scratch.file("tidy/._main.pap", "These words are no sentence.\n");
    std::os::unix::fs::symlink("nobody@host.123", scratch.dir().join("tidy/.#main.pap"))
        .expect("a dangling lock link");
    scratch.file("tidy/chapters.pap/notes.txt", "not a chapter\n");
    std::os::unix::fs::symlink("chapters.pap", scratch.dir().join("tidy/linked.pap"))
        .expect("a link to a folder");
    let (stdout, stderr, status) = pappaya_in(&scratch, &["run", "tidy"]);
    assert_eq!((stdout.as_str(), status), ("hi\n", 0), "{stderr}");
}

fn first_refusal_json(case: &str) -> serde_json::Value {
    let scratch = Scratch::new();
    let name = format!("{case}.pap");
    let text = std::fs::read_to_string(cases_dir().join(&name)).expect("the case's program");
    scratch.file(&name, &text);
    let (stdout, stderr, status) = pappaya_in(&scratch, &["check", "--json", &name]);
    assert_eq!((stderr.as_str(), status), ("", 3), "{case}");
    serde_json::from_str(&stdout).expect("one JSON value")
}

const ONE_NAME_FIXED_CASE: &str = "e15-fix-swaps-only-the-unknown-name";
const FIX_LINE: &str = "  = fix: ";

#[test]
fn a_fix_swaps_only_the_unknown_name_and_the_fixed_program_counts_one_to_three() {
    let scratch = Scratch::new();
    let name = format!("{ONE_NAME_FIXED_CASE}.pap");
    let program = std::fs::read_to_string(cases_dir().join(&name)).expect("the case's program");
    scratch.file(&name, &program);
    let (_, stderr, status) = pappaya_in(&scratch, &["check", &name]);
    assert_eq!(status, REFUSED, "{stderr}");
    let fix = stderr
        .lines()
        .find_map(|line| line.strip_prefix(FIX_LINE))
        .unwrap_or_else(|| panic!("no fix in {stderr}"));
    let refused = program.lines().nth(1).expect("the refused sentence");
    scratch.file(&name, &program.replacen(refused, fix, 1));
    let (stdout, stderr, status) = pappaya_in(&scratch, &["run", &name]);
    assert_eq!((stdout.as_str(), status), ("1\n2\n3\n", 0), "{stderr}");
}

const CORE_REFUSAL_CASE: &str = "e15-core-refusal-in-english-words";
const STRICT_ON_STANDARD_ERROR: [&str; 5] = ["E0", "(R", "Int", "var", "?"];

#[test]
fn a_core_refusal_shows_no_core_code_or_strict_word_as_text_and_keeps_both_in_json() {
    let scratch = Scratch::new();
    let name = format!("{CORE_REFUSAL_CASE}.pap");
    let program = std::fs::read_to_string(cases_dir().join(&name)).expect("the case's program");
    scratch.file(&name, &program);
    let (stdout, stderr, status) = pappaya_in(&scratch, &["check", &name]);
    assert_eq!((stdout.as_str(), status), ("", REFUSED), "{stderr}");
    assert!(
        stderr.starts_with(&format!("{DIAGNOSTICS_RULE} at ")),
        "{stderr}"
    );
    for strict in STRICT_ON_STANDARD_ERROR {
        assert!(!stderr.contains(strict), "{strict:?} in {stderr}");
    }
    let refusal = &first_refusal_json(CORE_REFUSAL_CASE)["refusals"][0];
    assert_eq!(
        (&refusal["code"], &refusal["rule"]),
        (&serde_json::json!("E0100"), &serde_json::json!("R1"))
    );
}

#[test]
fn check_json_gives_a_refusal_whole_with_its_shapes_in_order() {
    let place =
        |case: &str, sentence: &str| format!("{case}.pap, sentence 2 ({case}.pap:2:1): {sentence}");
    let wanted = [
        (
            "e1-heading-needs-a-space",
            serde_json::json!({"refusals": [{
                "chapter": null,
                "code": "G0001",
                "col": 1,
                "file": "e1-heading-needs-a-space.pap",
                "heading": "G0001 (E11) at e1-heading-needs-a-space.pap, sentence 1 (e1-heading-needs-a-space.pap:1:1): #Prices Say \"hi\".",
                "line": 1,
                "message": "no form of exact English fits this sentence",
                "rule": "E11",
                "sentence": "#Prices Say \"hi\".",
                "shapes": ["Let N be V.", "If C, S.", "Say V."],
            }]}),
        ),
        (
            "e6-and-or-mixed",
            serde_json::json!({"refusals": [{
                "chapter": null,
                "code": "G0002",
                "col": 1,
                "file": "e6-and-or-mixed.pap",
                "heading": format!("G0002 (E11) at {}", place("e6-and-or-mixed", "If the n is 1 and the n is 2 or the n is 3, say \"x\".")),
                "line": 2,
                "message": "this sentence has more than one meaning",
                "rule": "E11",
                "sentence": "If the n is 1 and the n is 2 or the n is 3, say \"x\".",
                "shapes": [],
            }]}),
        ),
        (
            "e8-if-after-if-comma",
            serde_json::json!({"refusals": [{
                "chapter": null,
                "code": "G0002",
                "col": 1,
                "file": "e8-if-after-if-comma.pap",
                "heading": format!("G0002 (E11) at {}", place("e8-if-after-if-comma", "If the x is 1, if the x is 2, say \"x\".")),
                "line": 2,
                "message": "this sentence has more than one meaning",
                "rule": "E11",
                "sentence": "If the x is 1, if the x is 2, say \"x\".",
                "shapes": [],
            }]}),
        ),
    ];
    for (case, want) in wanted {
        assert_eq!(first_refusal_json(case), want, "{case}");
    }
}

#[test]
fn check_json_gives_every_field_of_the_first_refusal_only() {
    let scratch = Scratch::new();
    scratch.file(
        "bad.pap",
        "Let the x be 5.\nSay \"a\".\nIf the x is 5 or 6, say \"eq\".\nSay the missingthing.\n",
    );
    let (stdout, stderr, status) = pappaya_in(&scratch, &["check", "--json", "bad.pap"]);
    assert_eq!((stderr.as_str(), status), ("", 3));
    let shown: serde_json::Value = serde_json::from_str(&stdout).expect("one JSON value");
    let refusals = shown["refusals"].as_array().expect("a list of refusals");
    let [no_condition] = refusals.as_slice() else {
        panic!("one refusal: {stdout}");
    };
    let mut keys: Vec<&str> = no_condition
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "chapter", "code", "col", "file", "heading", "line", "message", "rule", "sentence",
            "shapes"
        ]
    );
    assert_eq!(no_condition["code"], "G0003");
    assert_eq!(no_condition["rule"], "E5");
    assert_eq!(no_condition["file"], "bad.pap");
    assert_eq!(
        (no_condition["line"].as_u64(), no_condition["col"].as_u64()),
        (Some(3), Some(1))
    );
    assert_eq!(no_condition["chapter"], serde_json::Value::Null);
    assert_eq!(no_condition["sentence"], "If the x is 5 or 6, say \"eq\".");
    assert!(
        no_condition["heading"]
            .as_str()
            .is_some_and(|h| h.starts_with("G0003 (E5) at bad.pap, sentence 3 (bad.pap:3:1)"))
    );
    scratch.file(
        "alone.pap",
        "Each number is odd when it is more than 1 and it is less than 5 or it is 9.\nIf 3 is odd, say \"odd\".\n",
    );
    let (stdout, _, status) = pappaya_in(&scratch, &["check", "--json", "alone.pap"]);
    assert_eq!(status, 3);
    let shown: serde_json::Value = serde_json::from_str(&stdout).expect("one JSON value");
    let refusals = shown["refusals"].as_array().expect("a list of refusals");
    let [two_meanings] = refusals.as_slice() else {
        panic!("one refusal: {stdout}");
    };
    assert_eq!(two_meanings["code"], "G0002");
    assert_eq!(
        two_meanings["message"],
        "this sentence has more than one meaning"
    );
}

#[test]
fn a_control_character_reaches_the_terminal_as_its_picture_and_json_as_it_is() {
    let scratch = Scratch::new();
    let (stdout, stderr, status) = pappaya_in(&scratch, &["check", "missing-\u{7}.pap"]);
    assert_eq!((stdout.as_str(), status), ("", 66), "{stderr}");
    assert!(
        stderr.starts_with("pappaya: cannot read missing-\u{2407}.pap: "),
        "{stderr:?}"
    );
    assert!(!stderr.contains('\u{7}'), "{stderr:?}");
    scratch.file("bell.pap", "Say \"a\u{7}b\" plus \"c\".\n");
    let (stdout, stderr, status) = pappaya_in(&scratch, &["check", "bell.pap"]);
    assert_eq!((stdout.as_str(), status), ("", 3));
    assert_eq!(
        stderr,
        "G0009 (E5) at bell.pap, sentence 1 (bell.pap:1:1): Say \"a\u{2407}b\" plus \"c\".\n  plus adds numbers or decimals, and here both sides are texts\n\n"
    );
    let (stdout, _, status) = pappaya_in(&scratch, &["check", "--json", "bell.pap"]);
    assert_eq!(status, 3);
    let shown: serde_json::Value = serde_json::from_str(&stdout).expect("one JSON value");
    assert_eq!(
        shown["refusals"][0]["sentence"],
        "Say \"a\u{7}b\" plus \"c\"."
    );
    assert_eq!(
        shown["refusals"][0]["heading"],
        "G0009 (E5) at bell.pap, sentence 1 (bell.pap:1:1): Say \"a\u{7}b\" plus \"c\"."
    );
}

#[test]
fn a_reading_is_listed_only_when_the_terminal_shows_its_text_as_written() {
    let scratch = Scratch::new();
    scratch.file("bell.pap", "If true and true or false, say \"a\u{7}b\".\n");
    let (stdout, stderr, status) = pappaya_in(&scratch, &["check", "bell.pap"]);
    assert_eq!((stdout.as_str(), status), ("", 3));
    assert_eq!(
        stderr,
        "G0002 (E11) at bell.pap, sentence 1 (bell.pap:1:1): If true and true or false, say \"a\u{2407}b\".\n  this sentence has more than one meaning\n\n"
    );
    scratch.file("tab.pap", "If true and true or false, say \"a\tb\".\n");
    let (stdout, stderr, status) = pappaya_in(&scratch, &["check", "tab.pap"]);
    assert_eq!((stdout.as_str(), status), ("", 3));
    assert_eq!(
        stderr,
        "G0002 (E11) at tab.pap, sentence 1 (tab.pap:1:1): If true and true or false, say \"a\tb\".\n  this sentence has more than one meaning\n  = reading: If (true and true) or false, say \"a\tb\".\n  = reading: If true and (true or false), say \"a\tb\".\n\n"
    );
}

#[cfg(unix)]
#[test]
fn a_line_end_in_a_file_name_cannot_forge_a_line_of_a_refusal() {
    let scratch = Scratch::new();
    let name = "n\nG0001 fake.pap";
    scratch.file(name, "Say \"a\" plus \"b\".\n");
    let (stdout, stderr, status) = pappaya_in(&scratch, &["check", name]);
    assert_eq!((stdout.as_str(), status), ("", 3));
    assert_eq!(
        stderr,
        "G0009 (E5) at n\u{240a}G0001 fake.pap, sentence 1 (n\u{240a}G0001 fake.pap:1:1): Say \"a\" plus \"b\".\n  plus adds numbers or decimals, and here both sides are texts\n\n"
    );
    let (stdout, stderr, status) = pappaya_in(&scratch, &["check", "m\nfake.pap"]);
    assert_eq!((stdout.as_str(), status), ("", 66));
    assert!(
        stderr.starts_with("pappaya: cannot read m\u{240a}fake.pap: "),
        "{stderr:?}"
    );
    assert_eq!(stderr.lines().count(), 1, "{stderr:?}");
}

#[test]
fn a_duplicate_heading_is_quoted_as_it_was_written() {
    let case = "e1-composed-and-decomposed-titles-are-one";
    let refusal = &first_refusal_json(case)["refusals"][0];
    let written = "# Cliche\u{301}";
    assert_eq!(refusal["sentence"], written);
    assert_eq!(refusal["chapter"], "Clich\u{e9}");
    assert_eq!(refusal["code"], "G0006");
    assert_eq!(refusal["file"], format!("{case}.pap"));
    assert_eq!(refusal["line"], 3);
    assert_eq!(refusal["col"], 1);
    assert_eq!(refusal["rule"], "E4");
    let wanted = HeadingParts {
        code: "G0006".to_string(),
        rule: "E4".to_string(),
        chapter: "Clich\u{e9}".to_string(),
        file: format!("{case}.pap"),
        line: 3,
        col: 1,
        quotation: written.to_string(),
    };
    let heading = refusal["heading"].as_str().expect("a heading");
    assert_eq!(
        chapter_heading_parts(heading),
        Some(wanted.clone()),
        "{heading:?}"
    );
    let scratch = Scratch::new();
    let name = format!("{case}.pap");
    let text = std::fs::read_to_string(cases_dir().join(&name)).expect("the case's program");
    scratch.file(&name, &text);
    let (stdout, stderr, status) = pappaya_in(&scratch, &["check", &name]);
    assert_eq!((stdout.as_str(), status), ("", 3));
    let first = stderr.lines().next().unwrap_or_default();
    assert_eq!(chapter_heading_parts(first), Some(wanted), "{stderr:?}");
}

#[derive(Debug, Clone, PartialEq)]
struct HeadingParts {
    code: String,
    rule: String,
    chapter: String,
    file: String,
    line: u32,
    col: u32,
    quotation: String,
}

fn chapter_heading_parts(heading: &str) -> Option<HeadingParts> {
    let (code, rest) = heading.split_once(" (")?;
    let (rule, rest) = rest.split_once(") at heading of chapter ")?;
    let (placed, quotation) = rest.split_once("): ")?;
    let (chapter, location) = placed.rsplit_once(" (")?;
    let mut fields = location.rsplitn(3, ':');
    let col = fields.next()?.parse().ok()?;
    let line = fields.next()?.parse().ok()?;
    let file = fields.next()?;
    Some(HeadingParts {
        code: code.to_string(),
        rule: rule.to_string(),
        chapter: chapter.to_string(),
        file: file.to_string(),
        line,
        col,
        quotation: quotation.to_string(),
    })
}

#[test]
fn the_two_joiners_reach_the_terminal_as_they_are_and_other_format_characters_do_not() {
    let scratch = Scratch::new();
    for (written, shown) in [
        ("\u{200c}", "\u{200c}"),
        ("\u{200d}", "\u{200d}"),
        ("\u{200b}", "\u{fffd}"),
        ("\u{2028}", "\u{2424}"),
    ] {
        let name = format!("missing-{written}.pap");
        let (stdout, stderr, status) = pappaya_in(&scratch, &["check", &name]);
        assert_eq!((stdout.as_str(), status), ("", 66), "{written:?}");
        assert!(
            stderr.starts_with(&format!("pappaya: cannot read missing-{shown}.pap: ")),
            "{written:?}: {stderr:?}"
        );
        assert_eq!(stderr.lines().count(), 1, "{written:?}: {stderr:?}");
    }
}

const TICKET: &str =
    "Let the xs be a list of 4.\nLet 'out_0' be 1.\nSay the item at position 'out_0' in the xs.\n";
const TICKET_ABORT: &str = "R0002 (R15) at main.pap, sentence 3 (main.pap:3:1): Say the item at position 'out_0' in the xs.\n  there is no item at position 1: the list has 1 item\n\n";
const HELPER_MAIN: &str = "Say \"before\".\nShow using 2.\n";
const HELPER: &str = "To show using count (number):\n1. Let the xs be a list of 4.\n2. Say the item at position the count in the xs.\n";
const HELPER_ABORT: &str = "R0002 (R15) at helper.pap, sentence 3 (helper.pap:3:1): 2. Say the item at position the count in the xs.\n  there is no item at position 2: the list has 1 item\n\n";
const BUILT: &str = "built";
const TICKET_LINE: &str = "8 strict 4:5-4:39 sentence 3 file \"main.pap\" chapter - number 3 line 3 col 1 says \"Say the item at position 'out_0' in the xs.\"";
const HELPER_LINE: &str = "7 strict 3:5-3:39 sentence 5 file \"helper.pap\" chapter - number 3 line 3 col 1 says \"2. Say the item at position the count in the xs.\"";
const DIVE_MAIN: &str = "Dive using 0.\n";
const DIVE: &str = "To dive using n (number):\n1. Dive using n plus 1.\n";
const DIVE_ABORT: &str = "R0004 (R17) at helper.pap, sentence 2 (helper.pap:2:1): 1. Dive using n plus 1.\n  calls are nested more than 10000 deep\n\n";
const SAY_ABORT: &str = "R0005 (R18) at main.pap, sentence 1 (main.pap:1:1): Say \"hi\".\n  standard output could not be written\n\n";
const NO_SENTENCE: &str = "there is no sentence to point at";

fn executable_named(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

fn built_in(scratch: &Scratch, program: &str, extra: &[&str]) -> Output {
    pappaya("build", program, &shared_cache())
        .current_dir(scratch.dir())
        .args(["-o", &executable_named(BUILT)])
        .args(extra)
        .output()
        .expect("pappaya build starts")
}

fn said_by_run_and_binary(scratch: &Scratch, program: &str) -> [Output; 2] {
    said_with_stdout(scratch, program, Stdio::piped)
}

fn said_with_stdout(scratch: &Scratch, program: &str, stdout: impl Fn() -> Stdio) -> [Output; 2] {
    let run = pappaya("run", program, &shared_cache())
        .current_dir(scratch.dir())
        .stdin(Stdio::null())
        .stdout(stdout())
        .output()
        .expect("pappaya run starts");
    let built = built_in(scratch, program, &[]);
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    let native = command::colourless(Command::new(scratch.dir().join(executable_named(BUILT))))
        .current_dir(scratch.dir())
        .stdin(Stdio::null())
        .stdout(stdout())
        .output()
        .expect("the built program starts");
    [run, native]
}

#[test]
fn an_abort_names_its_sentence_as_written_in_run_and_in_the_built_program() {
    let scratch = Scratch::new();
    scratch.file("main.pap", TICKET);
    for said in said_by_run_and_binary(&scratch, "main.pap") {
        assert_eq!(said.status.code(), Some(2), "{}", text(&said.stderr));
        assert_eq!(text(&said.stderr), TICKET_ABORT);
    }
    assert!(!TICKET_ABORT.contains(STRICT_FILE) && !TICKET_ABORT.contains("out_1"));
    assert!(TICKET_ABORT.contains("'out_0'"));
}

#[test]
fn an_abort_in_a_procedure_of_another_file_names_that_file_and_sentence() {
    let scratch = Scratch::new();
    scratch.file("app/main.pap", HELPER_MAIN);
    scratch.file("app/helper.pap", HELPER);
    for said in said_by_run_and_binary(&scratch, "app") {
        assert_eq!(said.status.code(), Some(2), "{}", text(&said.stderr));
        assert_eq!(text(&said.stdout), "before\n");
        assert_eq!(text(&said.stderr), HELPER_ABORT);
    }
}

fn sentence_fields(report: &str) -> (&str, &str) {
    let heading = report.lines().next().expect("a heading");
    let (code, place) = heading
        .split_once(" at ")
        .unwrap_or_else(|| panic!("no place: {heading}"));
    let rule = code
        .split_once(" (")
        .map_or(code, |(_, rule)| rule.trim_end_matches(')'));
    assert!(rule.starts_with(['E', 'R']), "{heading}");
    (place, rule)
}

#[test]
fn a_core_refusal_an_interpreter_abort_and_a_native_abort_quote_the_same_sentence_fields() {
    let refused = Scratch::new();
    refused.file(
        "main.pap",
        "# Steps\n\nLet the name be \"ab\".\nSay the item at position 1 in the name.\n",
    );
    let (_, refusal, status) = pappaya_in(&refused, &["check", "main.pap"]);
    assert_eq!(status, REFUSED, "{refusal}");
    let aborting = Scratch::new();
    aborting.file(
        "main.pap",
        "# Steps\n\nLet the name be a list of 4.\nSay the item at position 1 in the name.\n",
    );
    let [run, native] = said_by_run_and_binary(&aborting, "main.pap");
    assert_eq!(text(&run.stderr), text(&native.stderr));
    let (refused_at, refused_rule) = sentence_fields(&refusal);
    let aborted = text(&run.stderr);
    let (aborted_at, aborted_rule) = sentence_fields(&aborted);
    let place = "chapter Steps, sentence 2 (main.pap:4:1): Say the item at position 1 in the name.";
    assert_eq!((refused_at, aborted_at), (place, place));
    assert_eq!((refused_rule, aborted_rule), (DIAGNOSTICS_RULE, "R15"));
}

#[test]
fn nested_calls_too_deep_abort_alike_in_run_and_in_a_built_folder_program() {
    let scratch = Scratch::new();
    scratch.file("app/main.pap", DIVE_MAIN);
    scratch.file("app/helper.pap", DIVE);
    for said in said_by_run_and_binary(&scratch, "app") {
        assert_eq!(said.status.code(), Some(2), "{}", text(&said.stderr));
        assert_eq!(text(&said.stderr), DIVE_ABORT);
    }
}

#[test]
fn output_that_cannot_be_written_aborts_alike_in_run_and_in_a_built_folder_program() {
    let scratch = Scratch::new();
    scratch.file("app/main.pap", "Say \"hi\".\n");
    scratch.file("read-only", "");
    let read_only =
        || Stdio::from(fs::File::open(scratch.dir().join("read-only")).expect("a file"));
    for said in said_with_stdout(&scratch, "app", read_only) {
        assert_eq!(said.status.code(), Some(2), "{}", text(&said.stderr));
        assert_eq!(text(&said.stderr), SAY_ABORT);
    }
}

#[test]
fn a_failed_final_write_after_an_unrelated_first_sentence_points_at_no_sentence() {
    let files = [pappaya_english::SourceFile {
        name: "main.pap".to_string(),
        text: "Say \"first\".\nAsk \"Name?\" and call the answer the name.\n".to_string(),
    }];
    let mut host = MemoryHost {
        arguments: Vec::new(),
        input: String::new(),
        stdout: String::new(),
        stderr: String::new(),
        closed: Some(Stream::Stderr),
    };
    let mut errors = Vec::new();
    let status = run_english(&files, &mut host, &mut errors, &pappaya_check::check);
    assert_eq!(status, 2);
    assert_eq!(host.stdout, "first\nName?\n");
    assert_eq!(
        text(&errors),
        "R0005 (R18) in the running program of main.pap: no sentence wrote the code where it stopped\n  the program's outcome could not be written\n\n"
    );
}

#[test]
fn an_abort_no_sentence_wrote_names_the_program_by_its_own_file_name() {
    let files = [pappaya_english::SourceFile {
        name: "deep/er/main.pap".to_string(),
        text: "Say \"first\".\nAsk \"Name?\" and call the answer the name.\n".to_string(),
    }];
    let mut host = MemoryHost {
        arguments: Vec::new(),
        input: String::new(),
        stdout: String::new(),
        stderr: String::new(),
        closed: Some(Stream::Stderr),
    };
    let mut errors = Vec::new();
    let status = run_english(&files, &mut host, &mut errors, &pappaya_check::check);
    assert_eq!(status, 2);
    let report = abort_report(i32::from(status), &text(&errors)).expect("an abort report");
    assert_eq!(
        (report.code.as_str(), report.rule.as_str()),
        ("R0005", "R18")
    );
    assert_eq!(
        report.stopped,
        Stopped::InTheRunningProgramOf("main.pap".to_string())
    );
}

fn emitted_map(scratch: &Scratch, program: &str) -> (SourceMap, String, usize) {
    let built = built_in(scratch, program, &["--emit-rust", EMITTED_RUST]);
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    let emitted = scratch.dir().join(EMITTED_RUST);
    let rendered = fs::read_to_string(emitted.join(pappaya_rust::MAP_FILE)).expect("the map");
    let map = SourceMap::parse(&rendered).expect("the map reads back");
    assert_eq!(map.render(), rendered);
    let rust = fs::read_to_string(emitted.join(PROGRAM_FILE)).expect("the program");
    (map, rendered, rust.lines().count())
}

#[test]
fn an_emitted_map_names_the_file_chapter_number_line_and_column_of_each_sentence() {
    let single = Scratch::new();
    single.file("main.pap", TICKET);
    let folder = Scratch::new();
    folder.file("app/main.pap", HELPER_MAIN);
    folder.file("app/helper.pap", HELPER);
    let pinned = [
        (
            &single,
            "main.pap",
            TICKET_LINE,
            8,
            ("main.pap", 3, 3),
            11..=46,
        ),
        (
            &folder,
            "app",
            HELPER_LINE,
            7,
            ("helper.pap", 3, 3),
            15..=64,
        ),
    ];
    for (scratch, program, line, number, (file, sentence, at), entry) in pinned {
        let (map, rendered, lines) = emitted_map(scratch, program);
        assert!(rendered.lines().any(|said| said == line), "{rendered}");
        let said = map.said(number).expect("a mapped line");
        assert_eq!(
            (
                said.place.file.as_str(),
                said.place.chapter.as_deref(),
                said.place.number,
                said.place.line,
                said.place.col
            ),
            (file, None, sentence, at, 1)
        );
        let unmapped: Vec<u32> = (1..=u32::try_from(lines).expect("a line count"))
            .filter(|line| map.origin(*line).is_none())
            .collect();
        let scaffolding: Vec<u32> = (1..=4).chain(entry.clone()).collect();
        assert_eq!(unmapped, scaffolding, "{program}");
        assert_eq!(*entry.end() as usize, lines, "{program}");
        for line in (1..=*entry.end()).filter(|line| !scaffolding.contains(line)) {
            assert!(map.said(line).is_some(), "{program}: line {line}");
        }
    }
}

#[cfg(unix)]
fn stub_rustc(scratch: &Scratch) -> PathBuf {
    let real =
        Toolchain::find(Rustc::Pinned, &scratch.dir().join("main.pap")).expect("the pinned rustc");
    let stub = scratch.dir().join("tools/rustc");
    let said = scratch.dir().join("tools/said.txt");
    fs::create_dir_all(stub.parent().expect("a folder")).expect("the tools folder");
    executable::write(
        &stub,
        &format!(
            "#!/bin/sh\ncase \" $* \" in\n*\" --crate-name {PROGRAM_CRATE} \"*) cat '{}' >&2; exit 1 ;;\nesac\nexec '{}' \"$@\"\n",
            said.display(),
            real.rustc_path().display()
        ),
    );
    stub
}

#[cfg(unix)]
fn refused_saying(
    scratch: &Scratch,
    stub: &Path,
    program: &str,
    said: &str,
    extra: &[&str],
) -> String {
    fs::write(scratch.dir().join("tools/said.txt"), said).expect("the stub's words");
    let built = pappaya("build", program, &shared_cache())
        .current_dir(scratch.dir())
        .env(pappaya_rust::build::RUSTC_VARIABLE, stub)
        .args(["-o", BUILT, ALLOW_OTHER_RUSTC])
        .args(extra)
        .output()
        .expect("pappaya build starts");
    assert_eq!(built.status.code(), Some(70), "{}", text(&built.stderr));
    let announced = format!(
        "pappaya: {ALLOW_OTHER_RUSTC}: building with {}, release {PINNED_RELEASE}; the pinned rustc is {PINNED_RELEASE}\n",
        stub.display()
    );
    text(&built.stderr)
        .strip_prefix(&announced)
        .unwrap_or_else(|| panic!("no announcement: {}", text(&built.stderr)))
        .to_string()
}

#[cfg(unix)]
#[test]
fn rustc_refusing_the_generated_rust_names_only_the_sentences_its_locations_came_from() {
    let scratch = Scratch::new();
    scratch.file("main.pap", TICKET);
    scratch.file("app/main.pap", HELPER_MAIN);
    scratch.file("app/helper.pap", HELPER);
    let stub = stub_rustc(&scratch);
    let refused = |program: &str| {
        format!(
            "pappaya: build of {program}: rustc refused the generated Rust; this is a bug in the Pappaya compiler\n"
        )
    };
    let ticket =
        "  at main.pap, sentence 3 (main.pap:3:1): Say the item at position 'out_0' in the xs.\n";
    let helper = "  at helper.pap, sentence 3 (helper.pap:3:1): 2. Say the item at position the count in the xs.\n";
    let nowhere = "  no sentence wrote that code\n";
    let kept_nowhere = format!(
        "  build with --emit-rust DIR to keep rustc's own output in DIR/{RUSTC_OUTPUT_FILE}\n"
    );
    for (program, said, place) in [
        (
            "main.pap",
            "error: stub\n  --> /w/src/program.rs:8:5\n",
            ticket,
        ),
        ("app", "error: stub\n  --> program.rs:7:5\n", helper),
        ("main.pap", "error: stub\n  --> program.rs:1:1\n", nowhere),
        (
            "main.pap",
            "error: stub quoting `program.rs:8:5` and program.rs:8\n",
            nowhere,
        ),
        (
            "main.pap",
            "error: stub\n  --> program.rs:9999:1\n",
            nowhere,
        ),
    ] {
        assert_eq!(
            refused_saying(&scratch, &stub, program, said, &[]),
            format!("{}{place}{kept_nowhere}", refused(program)),
            "{said:?}"
        );
    }
    let said = "error: stub\n  --> program.rs:8:5\n";
    let kept = refused_saying(&scratch, &stub, "main.pap", said, &["--emit-rust", "kept"]);
    let saved = Path::new("kept").join(RUSTC_OUTPUT_FILE);
    assert_eq!(
        kept,
        format!(
            "{}{ticket}  rustc's own output is in {}\n",
            refused("main.pap"),
            saved.display()
        )
    );
    assert_eq!(
        fs::read_to_string(scratch.dir().join(saved)).expect("rustc's own output"),
        said
    );
}

#[test]
fn an_error_with_no_sentence_names_its_file_folder_or_command() {
    let scratch = Scratch::new();
    scratch.file("lonely/other.pap", "Say \"x\".\n");
    scratch.file("main.pap", TICKET);
    let missing_rustc = pappaya("build", "main.pap", &shared_cache())
        .current_dir(scratch.dir())
        .env(
            pappaya_rust::build::RUSTC_VARIABLE,
            scratch.dir().join("no-rustc"),
        )
        .args([ALLOW_OTHER_RUSTC])
        .output()
        .expect("pappaya build starts");
    let missing_file = fs::read(scratch.dir().join("missing.pap"))
        .expect_err("no such file")
        .to_string();
    let said = [
        (pappaya_in(&scratch, &["run", "missing.pap"]), 66, format!("pappaya: cannot read missing.pap: {missing_file}; there is no sentence to point at\n")),
        (pappaya_in(&scratch, &["check", "lonely"]), 64, "pappaya: lonely: a folder program holds its statements in `main.pap`; there is no sentence to point at\n".to_string()),
        (
            (text(&missing_rustc.stdout), text(&missing_rustc.stderr), missing_rustc.status.code().unwrap_or(-1)),
            69,
            format!("pappaya: cannot run rustc ({}: {missing_file}); `pappaya build` runs rustc {PINNED_RELEASE} from the rustup root, or with {ALLOW_OTHER_RUSTC} the rustc RUSTC names, else the first on PATH; there is no sentence to point at\n", scratch.dir().join("no-rustc").display()),
        ),
    ];
    for ((stdout, stderr, status), want_status, want) in said {
        assert_eq!(
            (stdout.as_str(), stderr.as_str(), status),
            ("", want.as_str(), want_status)
        );
    }
    let (stdout, flagged, status) = pappaya_in(&scratch, &["build", "main.pap", "--bad-flag"]);
    assert_eq!((stdout.as_str(), status), ("", 64), "{flagged}");
    assert!(
        flagged.starts_with("error: unexpected argument '--bad-flag' found\n"),
        "{flagged}"
    );
    assert!(
        flagged.ends_with(&format!("\npappaya build: {NO_SENTENCE}\n")),
        "{flagged}"
    );
    assert_eq!(
        pappaya_in(&scratch, &["build", "main.pap", "-o", "main.pap"]),
        (
            String::new(),
            format!(
                "pappaya build: main.pap is the program file main.pap; name another output with -o; {NO_SENTENCE}\n"
            ),
            64
        )
    );
}

fn english_files(case: &Case) -> Vec<pappaya_english::SourceFile> {
    let dir = &case.dir;
    let file = |name: String, path: PathBuf| pappaya_english::SourceFile {
        name,
        text: fs::read_to_string(path).expect("a case file"),
    };
    match case.english_source() {
        EnglishSource::File => {
            let name = format!("{}.pap", case.name);
            vec![file(name.clone(), dir.join(name))]
        }
        EnglishSource::Folder => {
            let folder = dir.join(&case.name);
            pappaya_english::english_files_in(&folder)
                .expect("a case folder")
                .into_iter()
                .map(|name| file(name.clone(), folder.join(name)))
                .collect()
        }
        EnglishSource::Says => vec![pappaya_english::SourceFile {
            name: format!("{}.pap", case.name),
            text: case.tagged("says:").join("\n") + "\n",
        }],
    }
}

fn made_names(files: &[pappaya_english::SourceFile]) -> BTreeSet<String> {
    let Ok(mapped) = pappaya_english::read(files) else {
        return BTreeSet::new();
    };
    let written: BTreeSet<&str> = files.iter().flat_map(|file| words(&file.text)).collect();
    words(&pappaya_syntax::render(&mapped))
        .filter(|word| word.starts_with(|c: char| c.is_alphabetic() || c == '_'))
        .filter(|word| !written.contains(word) && !written.contains(capitalized(word).as_str()))
        .map(str::to_string)
        .collect()
}

fn capitalized(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
}

fn strings_in(value: &serde_json::Value, found: &mut Vec<String>) {
    match value {
        serde_json::Value::String(text) => found.push(text.clone()),
        serde_json::Value::Array(items) => items.iter().for_each(|item| strings_in(item, found)),
        serde_json::Value::Object(fields) => fields.values().for_each(|v| strings_in(v, found)),
        _ => {}
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Stopped {
    At {
        file: String,
        chapter: Option<String>,
        number: usize,
        line: usize,
        col: usize,
        sentence: String,
    },
    InTheRunningProgramOf(String),
}

#[derive(Debug, PartialEq, Eq)]
struct AbortReport {
    status: i32,
    code: String,
    rule: String,
    stopped: Stopped,
    reason: String,
}

fn stopped_at(at: &str) -> Option<Stopped> {
    let (place, sentence) = at.split_once("): ")?;
    let (named, position) = place.rsplit_once(" (")?;
    let (container, number) = named.rsplit_once(", sentence ")?;
    let mut parts = position.rsplitn(3, ':');
    let col = parts.next()?.parse().ok()?;
    let line = parts.next()?.parse().ok()?;
    let file = parts.next()?.to_string();
    let chapter = match container.strip_prefix("chapter ") {
        Some(title) => Some(title.to_string()),
        None if container == file => None,
        None => return None,
    };
    Some(Stopped::At {
        file,
        chapter,
        number: number.parse().ok()?,
        line,
        col,
        sentence: sentence.to_string(),
    })
}

fn abort_report(status: i32, said: &str) -> Option<AbortReport> {
    let mut lines = said.lines();
    let heading = lines.next()?;
    let reason = lines.next()?.strip_prefix("  ")?.to_string();
    let (code, rest) = heading.split_once(" (")?;
    let (rule, rest) = rest.split_once(") ")?;
    let stopped = match rest.strip_prefix("in the running program of ") {
        Some(program) => Stopped::InTheRunningProgramOf(
            program
                .strip_suffix(": no sentence wrote the code where it stopped")?
                .to_string(),
        ),
        None => stopped_at(rest.strip_prefix("at ")?)?,
    };
    let numbered = |text: &str, letter: char, digits: usize| {
        text.strip_prefix(letter).is_some_and(|number| {
            (digits == 0 || number.len() == digits)
                && !number.is_empty()
                && number.bytes().all(|b| b.is_ascii_digit())
        })
    };
    (numbered(code, 'R', 4) && numbered(rule, 'R', 0) && lines.all(str::is_empty)).then(|| {
        AbortReport {
            status,
            code: code.to_string(),
            rule: rule.to_string(),
            stopped,
            reason,
        }
    })
}

fn native_abort(case: &Case, program: &str, scratch: &Scratch) -> Outcome {
    let built = pappaya("build", program, &shared_cache())
        .current_dir(scratch.dir())
        .output()
        .expect("pappaya build starts");
    assert_eq!(
        built.status.code(),
        Some(0),
        "{}: {}",
        case.name,
        text(&built.stderr)
    );
    let mut native =
        command::colourless(Command::new(scratch.dir().join(binary_of(case, program))));
    native.args(case.tagged("argument:"));
    ran(native, scratch.dir(), case)
}

fn abort_leak(
    case: &Case,
    files: &[pappaya_english::SourceFile],
    made: &BTreeSet<String>,
    said: &[Outcome],
) -> Option<String> {
    let reports: Vec<Option<AbortReport>> = said
        .iter()
        .map(|outcome| abort_report(outcome.status, &text(&outcome.stderr)))
        .collect();
    let Some(Some(report)) = reports.first() else {
        return Some(format!(
            "{}: {:?} is not an abort report",
            case.name,
            text(&said[0].stderr)
        ));
    };
    if reports.iter().any(|other| other.as_ref() != Some(report)) {
        return Some(format!(
            "{}: run and the built program differ: {reports:?}",
            case.name
        ));
    }
    let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
    let (file, written) = match &report.stopped {
        Stopped::At {
            file,
            chapter,
            sentence,
            ..
        } => (
            file,
            vec![chapter.as_deref().unwrap_or(""), sentence.as_str()],
        ),
        Stopped::InTheRunningProgramOf(program) => (program, Vec::new()),
    };
    let leaked = written
        .into_iter()
        .chain([report.reason.as_str()])
        .flat_map(words)
        .find(|word| made.contains(*word));
    (report.status != 2 || !names.contains(&file.as_str()) || leaked.is_some())
        .then(|| format!("{}: {report:?} leaks {leaked:?}", case.name))
}

fn unwritten_names_failure(case: &Case) -> Option<String> {
    let scratch = Scratch::new();
    let program = place_program(case, &scratch);
    let checked = pappaya("check", &program, &shared_cache())
        .current_dir(scratch.dir())
        .arg("--json")
        .output()
        .expect("pappaya check starts");
    let json: serde_json::Value =
        serde_json::from_slice(&checked.stdout).expect("check --json gives one JSON value");
    let mut fields = Vec::new();
    strings_in(&json, &mut fields);
    let files = english_files(case);
    let made = made_names(&files);
    let leak = fields.iter().find_map(|field| {
        let unnamed = files
            .iter()
            .fold(field.clone(), |field, file| field.replace(&file.name, ""));
        let named = words(&unnamed).find(|word| made.contains(*word));
        (field.contains(STRICT_FILE) || named.is_some())
            .then(|| format!("{}: {field:?} names {named:?} or {STRICT_FILE}", case.name))
    });
    if leak.is_some() || !(case.accepted() && case.status() == 2) {
        return leak;
    }
    let run = ran(running(&program, case), scratch.dir(), case);
    let native = native_abort(case, &program, &scratch);
    abort_leak(case, &files, &made, &[run, native])
}

#[test]
fn no_diagnostic_field_of_an_english_case_names_the_strict_file_or_a_made_name() {
    let ticket = [pappaya_english::SourceFile {
        name: "main.pap".to_string(),
        text: TICKET.to_string(),
    }];
    let made = made_names(&ticket);
    assert!(made.contains("main") && made.contains("out_1"), "{made:?}");
    let cases = cases();
    assert!(cases.iter().any(|case| case.status() == 2));
    assert_eq!(
        in_parallel(&cases, unwritten_names_failure),
        Vec::<String>::new()
    );
}

#[test]
fn a_gone_line_must_name_a_given_file_that_nothing_writes() {
    let case = |lines: &[&str]| Case {
        dir: cases_dir(),
        name: "gone".to_string(),
        lines: lines.iter().map(|line| (*line).to_string()).collect(),
    };
    let moved = case(&["file: a.txt hi", "written: b.txt hi", "gone: a.txt"]);
    assert_eq!(
        files_left(&moved).into_keys().collect::<Vec<_>>(),
        [PathBuf::from("b.txt")]
    );
    for lines in [
        &["written: b.txt hi", "gone: b.txt"][..],
        &["file: a.txt hi", "gone: c.txt"],
        &["file: a.txt hi", "written: a.txt new", "gone: a.txt"],
    ] {
        let refused = std::panic::catch_unwind(|| files_left(&case(lines)));
        assert!(refused.is_err(), "{lines:?}");
    }
}
