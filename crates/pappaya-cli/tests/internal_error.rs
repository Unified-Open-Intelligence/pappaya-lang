mod bounded;
mod command;
mod root;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Output, Stdio};

use pappaya_cli::diagnostics::{self, Form};
use root::repo_root;
use serde_json::{Value, json};

const CHILD: &str = "PAPPAYA_TEST_INTERNAL_ERROR_CHILD";
const CHILD_IN_THE_FORMAT: &str = "PAPPAYA_TEST_INTERNAL_ERROR_IN_THE_FORMAT";
const SENTINEL: &str = "internal-error-sentinel-5c1e";
const REPORT: &str = concat!(
    "pappaya ",
    env!("CARGO_PKG_VERSION"),
    ": internal error, please report it at ",
    "https://pappaya.org/about"
);
const STATUS: i32 = 70;
const UNWRITTEN_STATUS: i32 = 74;
const HOOK_FILE: &str = "crates/pappaya-cli/src/internal_error.rs";
const NATIVE_HOOK_FILE: &str = "crates/pappaya-rt/src/context.rs";
const MAIN_FILE: &str = "crates/pappaya-cli/src/main.rs";
const MAIN_OPENING: &str = "fn main() -> ExitCode {";
const INSTALL_CALL: &str = "internal_error::install()";
const BUILT_IN_FLAGS: [&str; 4] = ["-h", "--help", "-V", "--version"];

type Check = fn();

const CHECKS: [(&str, Check); 8] = [
    (
        "a_panic_prints_only_the_report_line_and_exits_70",
        a_panic_prints_only_the_report_line_and_exits_70,
    ),
    (
        "a_panic_whose_report_cannot_be_written_exits_74",
        a_panic_whose_report_cannot_be_written_exits_74,
    ),
    (
        "with_rust_backtrace_the_report_line_comes_first_then_the_backtrace",
        with_rust_backtrace_the_report_line_comes_first_then_the_backtrace,
    ),
    (
        "under_the_format_a_panic_writes_one_internal_object_then_the_end_line",
        under_the_format_a_panic_writes_one_internal_object_then_the_end_line,
    ),
    (
        "main_installs_the_hook_before_it_reads_the_command_line",
        main_installs_the_hook_before_it_reads_the_command_line,
    ),
    (
        "the_help_lists_no_flag_beyond_help_and_version",
        the_help_lists_no_flag_beyond_help_and_version,
    ),
    (
        "the_flag_check_sees_a_new_short_or_long_flag",
        the_flag_check_sees_a_new_short_or_long_flag,
    ),
    (
        "only_the_cli_and_native_runtime_set_panic_hooks",
        only_the_cli_and_native_runtime_set_panic_hooks,
    ),
];

fn main() -> ExitCode {
    if std::env::var_os(CHILD).is_some() {
        pappaya_cli::internal_error::install();
        if std::env::var_os(CHILD_IN_THE_FORMAT).is_some() {
            diagnostics::choose(Form::Json);
        }
        panic!("{SENTINEL}");
    }
    let failed: Vec<&str> = CHECKS
        .iter()
        .filter(|(name, check)| {
            let passed = catch_unwind(*check).is_ok();
            println!("test {name} ... {}", if passed { "ok" } else { "FAILED" });
            !passed
        })
        .map(|(name, _)| *name)
        .collect();
    if failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        println!("failed: {}", failed.join(", "));
        ExitCode::FAILURE
    }
}

fn child(backtrace: Option<&str>, stderr: Stdio) -> Output {
    child_in(Form::Text, backtrace, stderr)
}

fn child_in(form: Form, backtrace: Option<&str>, stderr: Stdio) -> Output {
    let mut command = Command::new(std::env::current_exe().expect("this test binary"));
    if form == Form::Json {
        command.env(CHILD_IN_THE_FORMAT, "1");
    }
    command
        .env(CHILD, "1")
        .env_remove("RUST_BACKTRACE")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(stderr);
    if let Some(setting) = backtrace {
        command.env("RUST_BACKTRACE", setting);
    }
    bounded::output(bounded::started(&mut command))
}

fn read_only_stream() -> File {
    let file_name = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("internal-error-read-only");
    fs::write(&file_name, "").expect("an empty file for the stream");
    File::open(&file_name).expect("the stream's file opens for reading only")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("UTF-8 output")
}

fn a_panic_prints_only_the_report_line_and_exits_70() {
    let out = child(None, Stdio::piped());
    let stderr = text(&out.stderr);
    assert_eq!(stderr, format!("{REPORT}\n"), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert_eq!(out.status.code(), Some(STATUS), "{out:?}");
    assert!(!stderr.contains(SENTINEL), "{out:?}");
}

fn a_panic_whose_report_cannot_be_written_exits_74() {
    let out = child(None, Stdio::from(read_only_stream()));
    assert!(out.stdout.is_empty(), "{out:?}");
    assert_eq!(out.status.code(), Some(UNWRITTEN_STATUS), "{out:?}");
}

fn with_rust_backtrace_the_report_line_comes_first_then_the_backtrace() {
    let out = child(Some("1"), Stdio::piped());
    let stderr = text(&out.stderr);
    assert!(stderr.starts_with(&format!("{REPORT}\n")), "{out:?}");
    assert!(stderr.lines().count() >= 2, "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert_eq!(out.status.code(), Some(STATUS), "{out:?}");
    assert!(!stderr.contains(SENTINEL), "{out:?}");
}

fn under_the_format_a_panic_writes_one_internal_object_then_the_end_line() {
    for backtrace in [None, Some("1")] {
        let out = child_in(Form::Json, backtrace, Stdio::piped());
        let stderr = text(&out.stderr);
        let lines: Vec<Value> = stderr
            .split_terminator('\n')
            .map(|line| serde_json::from_str(line).expect("a line of JSON"))
            .collect();
        assert!(stderr.ends_with('\n'), "{out:?}");
        assert_eq!(lines.len(), 2, "{out:?}");
        let message = lines[0]["message"].as_str().expect("a message");
        let mut object = lines[0].clone();
        object["message"] = json!(REPORT);
        assert_eq!(
            object,
            json!({"version": 1, "stage": "internal", "severity": "error", "message": REPORT, "code": null, "rule": null, "file": null, "range": null, "chapter": null, "sentence": null, "fix": null}),
            "{out:?}"
        );
        assert_eq!(
            lines[1],
            json!({"version": 1, "end": true, "count": 1, "stopped": false}),
            "{out:?}"
        );
        match backtrace {
            None => assert_eq!(message, REPORT, "{out:?}"),
            Some(_) => assert!(message.starts_with(&format!("{REPORT}\n")), "{out:?}"),
        }
        assert!(!stderr.contains(SENTINEL), "{out:?}");
        assert!(out.stdout.is_empty(), "{out:?}");
        assert_eq!(out.status.code(), Some(STATUS), "{out:?}");
    }
    let unwritten = child_in(Form::Json, None, Stdio::from(read_only_stream()));
    assert_eq!(
        unwritten.status.code(),
        Some(UNWRITTEN_STATUS),
        "{unwritten:?}"
    );
}

fn main_installs_the_hook_before_it_reads_the_command_line() {
    let source = fs::read_to_string(repo_root().join(MAIN_FILE)).expect("main.rs is readable");
    let body = source
        .split_once(MAIN_OPENING)
        .map(|(_, body)| body)
        .unwrap_or_else(|| panic!("{MAIN_FILE} has no `{MAIN_OPENING}`"));
    let first_statement = body
        .split_once(';')
        .map(|(statement, _)| statement.trim())
        .expect("main has a statement");
    assert_eq!(first_statement, INSTALL_CALL, "{MAIN_FILE}");
}

fn flag_spellings(help: &str) -> BTreeSet<&str> {
    help.lines()
        .skip_while(|line| *line != "Options:")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .flat_map(|line| {
            line.split_whitespace()
                .take_while(|word| word.starts_with('-'))
                .map(|word| word.trim_end_matches(','))
        })
        .collect()
}

fn lists_only_the_built_in_flags(help: &str) -> bool {
    flag_spellings(help) == BTreeSet::from(BUILT_IN_FLAGS)
}

fn top_level_help() -> String {
    let out = command::pappaya()
        .arg("--help")
        .output()
        .expect("pappaya runs");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    text(&out.stdout)
}

fn the_help_lists_no_flag_beyond_help_and_version() {
    let help = top_level_help();
    assert!(lists_only_the_built_in_flags(&help), "{help}");
}

fn the_flag_check_sees_a_new_short_or_long_flag() {
    let help = top_level_help();
    for added in [
        "  -x             Something new",
        "      --extra    Something new",
    ] {
        let widened = help.replacen("Options:\n", &format!("Options:\n{added}\n"), 1);
        assert_ne!(widened, help, "the help has an Options section");
        assert!(!lists_only_the_built_in_flags(&widened), "{widened}");
    }
}

fn rust_files_under(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).expect("folder listed") {
        let entry_path = entry.expect("directory entry").path();
        if entry_path.is_dir() {
            rust_files_under(&entry_path, found);
        } else if entry_path
            .extension()
            .is_some_and(|extension| extension == "rs")
        {
            found.push(entry_path);
        }
    }
}

fn only_the_cli_and_native_runtime_set_panic_hooks() {
    let root = repo_root();
    let mut sources = Vec::new();
    for entry in fs::read_dir(root.join("crates")).expect("crates listed") {
        let source_folder = entry.expect("directory entry").path().join("src");
        if source_folder.is_dir() {
            rust_files_under(&source_folder, &mut sources);
        }
    }
    let mut setting: Vec<String> = sources
        .iter()
        .filter(|path| {
            fs::read_to_string(path)
                .expect("readable source")
                .contains("set_hook")
        })
        .map(|path| {
            path.strip_prefix(&root)
                .expect("a path in the repository")
                .display()
                .to_string()
        })
        .collect();
    setting.sort();
    assert_eq!(setting, [HOOK_FILE, NATIVE_HOOK_FILE]);
}
