mod command;
mod english_example_runs;
mod example_runs;

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use english_example_runs::{EnglishExampleRun, english_example_runs};
use example_runs::EXAMPLE_RUNS;
use pappaya_cli::conformance::Workspace;
use pappaya_rust::build::CACHE_VARIABLE;

const RENAME: &str = "rename.pap";

fn text(bytes: &[u8]) -> String {
    std::str::from_utf8(bytes)
        .expect("UTF-8 example output")
        .to_owned()
}

fn scratch() -> Workspace {
    Workspace::create_in(&std::env::temp_dir()).expect("a scratch folder of its own")
}

fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

#[test]
fn every_example_run_gives_its_recorded_result() {
    for example in &EXAMPLE_RUNS {
        let stdin = example.stdin.map_or_else(Stdio::null, |name| {
            Stdio::from(File::open(examples().join(name)).expect("example input"))
        });
        let output = command::pappaya()
            .current_dir(examples())
            .arg("run")
            .arg(example.program)
            .args(example.args)
            .stdin(stdin)
            .output()
            .expect("pappaya runs");
        assert_eq!(
            (
                output.status.code(),
                String::from_utf8(output.stdout).expect("utf-8 stdout"),
                String::from_utf8(output.stderr).expect("utf-8 stderr"),
            ),
            (
                Some(example.status),
                example.stdout.to_string(),
                example.stderr.to_string()
            ),
            "{} {}",
            example.program,
            example.args.join(" ")
        );
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    status: Option<i32>,
    stdout: String,
    stderr: String,
    files: BTreeMap<PathBuf, Vec<u8>>,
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

fn fresh_copy(example: &EnglishExampleRun) -> Workspace {
    let scratch = scratch();
    fs::copy(
        examples().join(example.program),
        scratch.folder().join(example.program),
    )
    .expect("the example copied");
    let data = scratch.folder().join("data");
    fs::create_dir(&data).expect("a data folder");
    for entry in fs::read_dir(examples().join("data")).expect("the example data") {
        let entry_path = entry.expect("an entry").path();
        fs::copy(
            &entry_path,
            data.join(entry_path.file_name().expect("a name")),
        )
        .expect("a fixture copied");
    }
    scratch
}

fn outcome(mut command: Command, folder: &Path, example: &EnglishExampleRun) -> Outcome {
    let stdin = example.stdin.map_or_else(Stdio::null, |name| {
        Stdio::from(File::open(folder.join(name)).expect("example input"))
    });
    let output = command
        .current_dir(folder)
        .args(example.args)
        .stdin(stdin)
        .output()
        .expect("the example starts");
    Outcome {
        status: output.status.code(),
        stdout: text(&output.stdout),
        stderr: text(&output.stderr),
        files: files_in(folder),
    }
}

fn recorded(example: &EnglishExampleRun, before: &Workspace) -> Outcome {
    let mut files = files_in(before.folder());
    if let (RENAME, 0, [from, to]) = (example.program, example.status, example.args) {
        let bytes = files
            .remove(Path::new(from))
            .expect("the renamed file is a fixture");
        files.insert(PathBuf::from(to), bytes);
    }
    Outcome {
        status: Some(example.status),
        stdout: example.stdout.to_string(),
        stderr: example.stderr.to_string(),
        files,
    }
}

fn built(program: &str) -> Workspace {
    let into = scratch();
    assert!(
        files_in(into.folder()).is_empty(),
        "{program} needs a fresh folder"
    );
    let binary = into.folder().join(program.trim_end_matches(".pap"));
    let copy = into.folder().join(program);
    fs::copy(examples().join(program), &copy).expect("the example copied");
    let reading = command::pappaya()
        .arg("explain")
        .arg(&copy)
        .output()
        .expect("pappaya explain starts");
    assert!(
        reading.status.success() && reading.stderr.is_empty(),
        "{program}: {}",
        text(&reading.stderr)
    );
    assert!(!reading.stdout.is_empty(), "empty reading for {program}");
    let readings = scratch();
    let explained = readings.folder().join(format!("explained-{program}"));
    fs::write(&explained, &reading.stdout).expect("the explanation saved");
    let repeated = command::pappaya()
        .arg("explain")
        .arg(&explained)
        .output()
        .expect("the explanation reads back");
    assert_eq!(repeated, reading, "read-back of {program}");
    let build = command::pappaya()
        .current_dir(into.folder())
        .env(
            CACHE_VARIABLE,
            Path::new(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache"),
        )
        .arg("build")
        .arg(&copy)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("pappaya build starts");
    assert!(
        build.status.success() && build.stdout.is_empty() && build.stderr.is_empty(),
        "{program}: {}",
        text(&build.stderr)
    );
    into
}

#[test]
fn every_english_example_runs_and_builds_alike_from_fresh_folders() {
    let runs = english_example_runs();
    assert_eq!(runs.len(), 32);
    let mut programs: Vec<&str> = runs.iter().map(|example| example.program).collect();
    programs.dedup();
    assert_eq!(
        programs,
        [
            RENAME,
            "csv-header.pap",
            "reverse-words.pap",
            "initials.pap",
            "times-table.pap",
            "word-count.pap",
            "csv-total.pap",
            "validate.pap"
        ]
    );
    let built: BTreeMap<&str, Workspace> = programs
        .iter()
        .map(|program| (*program, built(program)))
        .collect();
    for example in &runs {
        let shown = format!("{} {}", example.program, example.args.join(" "));
        let interpreted = fresh_copy(example);
        let want = recorded(example, &interpreted);
        let mut run = command::pappaya();
        run.arg("run").arg(example.program);
        let ran = outcome(run, interpreted.folder(), example);
        let native = fresh_copy(example);
        let binary = Command::new(
            built[example.program]
                .folder()
                .join(example.program.trim_end_matches(".pap")),
        );
        let native = outcome(binary, native.folder(), example);
        assert_eq!(ran, want, "pappaya run of {shown}");
        assert_eq!(native, want, "the built program of {shown}");
    }
}
