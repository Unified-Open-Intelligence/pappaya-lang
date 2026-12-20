#[cfg(unix)]
mod bounded;
mod command;
mod common;
mod every_program;
mod feed;
#[cfg(unix)]
mod mode;
mod programs;
mod root;
mod run;

use std::fs;
#[cfg(unix)]
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::{Scratch, text};
#[cfg(unix)]
use mode::{bypasses_permissions, set_mode};
use pappaya_cli::conformance::run_suite;
use pappaya_syntax::{FormatError, format, parse, shape};
use root::repo_root;
use run::pappaya;

fn repo_programs() -> Vec<PathBuf> {
    every_program::programs_ending_in("papx")
}

fn pappaya_with_input(args: &[&str], input: &str) -> Output {
    pappaya_with_input_and_switches(args, input, &[])
}

fn pappaya_with_input_and_switches(
    args: &[&str],
    input: &str,
    switches: &[(&str, &str)],
) -> Output {
    let child = command::pappaya()
        .args(args)
        .envs(switches.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("pappaya starts");
    feed::output(child, input.as_bytes())
}

const UNFORMATTED: &str = "function main()->Int{return 1+2;}";
const FORMATTED: &str = "function main() -> Int {\n    return 1 + 2;\n}\n";

#[test]
fn every_program_in_the_repository_formats_to_the_same_tree_and_stays_put() {
    let mut formatted_count = 0;
    let mut problems = Vec::new();
    for path in repo_programs() {
        let source = fs::read_to_string(&path).expect("readable program");
        let Ok(program) = parse(&source) else {
            continue;
        };
        match format(&source) {
            Ok(text) => {
                formatted_count += 1;
                let again = parse(&text).expect("formatted text parses");
                if shape(&again) != shape(&program) {
                    problems.push(format!("{}: the tree changed", path.display()));
                }
                if format(&text).ok().as_ref() != Some(&text) {
                    problems.push(format!("{}: formatting twice differs", path.display()));
                }
                if text.lines().any(|line| line != line.trim_end())
                    || !(text.is_empty() || text.ends_with('\n'))
                {
                    problems.push(format!("{}: untidy line ends", path.display()));
                }
            }
            Err(error) => problems.push(format!("{}: {error:?}", path.display())),
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(
        formatted_count >= 250,
        "only {formatted_count} programs were formatted"
    );
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("folder made");
    for entry in fs::read_dir(from).expect("folder listed") {
        let entry_path = entry.expect("directory entry").path();
        let target = to.join(entry_path.file_name().expect("a name"));
        if entry_path.is_dir() {
            copy_tree(&entry_path, &target);
        } else {
            fs::copy(&entry_path, &target).expect("file copied");
        }
    }
}

fn has_position_check(expect: &Path) -> bool {
    fs::read_to_string(expect)
        .expect("readable expectation")
        .lines()
        .any(|line| line.starts_with("at:"))
}

fn drop_position_check(expect: &Path) {
    let text = fs::read_to_string(expect).expect("readable expectation");
    let kept: String = text
        .lines()
        .filter(|line| !line.starts_with("at:"))
        .map(|line| format!("{line}\n"))
        .collect();
    fs::write(expect, kept).expect("expectation written");
}

#[test]
fn the_conformance_suite_still_passes_once_every_program_is_formatted() {
    let scratch = Scratch::new();
    let copy = scratch.dir().join("conformance");
    copy_tree(&repo_root().join("conformance"), &copy);
    let programs = programs::programs_under(&copy, "papx");
    let mut positioned = Vec::new();
    for program in programs {
        let source = fs::read_to_string(&program).expect("readable program");
        match format(&source) {
            Ok(text) if text != source => {
                fs::write(&program, text).expect("program written");
                let expect = program.with_extension("expect");
                if has_position_check(&expect) {
                    positioned.push(program);
                }
            }
            Ok(_) | Err(FormatError::Syntax(_)) => {}
            Err(error) => panic!("{}: {error:?}", program.display()),
        }
    }
    let spec = repo_root().join("spec/pappaya-v0.md");
    let mut moved: Vec<PathBuf> = run_suite(&copy, &spec)
        .failed
        .into_iter()
        .map(|(program, _)| program)
        .collect();
    moved.sort();
    positioned.sort();
    assert!(
        !moved.is_empty() && moved.iter().all(|program| positioned.contains(program)),
        "with `at:` kept, only changed programs with a position may fail, and one must: {moved:?}"
    );
    for program in &moved {
        drop_position_check(&program.with_extension("expect"));
    }
    let guide = fs::read_to_string(repo_root().join("docs/guide/13-building-and-running.md"))
        .expect("the build guide");
    let claim = format!(
        "of the {} changed programs that have an `at:` position, formatting moves {}, which is left out (its code is still checked), and the other {} still pass with theirs",
        positioned.len(),
        moved.len(),
        positioned.len() - moved.len()
    );
    assert!(guide.contains(&claim), "the build guide must say {claim:?}");
    let report = run_suite(&copy, &spec);
    assert!(
        report.failed.is_empty() && report.is_clean(),
        "after formatting: {:?}",
        report.failed
    );
}

fn display_difference(label: &str) -> String {
    difference(label).replacen("\t(formatted)", " (formatted)", 1)
}

const WITH_CONTROLS: &str = "function main() {\n\tlet s = \"a\u{1b}b\";\n}\n";

fn displayed_with_controls(label: &str) -> String {
    format!(
        "--- {label}\n+++ {label} (formatted)\n@@ -1,3 +1,3 @@\n function main() {{\n-\u{2409}let s = \"a\u{241b}b\";\n+    let s = \"a\u{241b}b\";\n }}\n"
    )
}

fn difference(label: &str) -> String {
    format!(
        "--- {label}\n+++ {label}\t(formatted)\n@@ -1 +1,3 @@\n-{UNFORMATTED}\n\\ No newline at end of file\n+function main() -> Int {{\n+    return 1 + 2;\n+}}\n"
    )
}

#[test]
fn check_shows_a_unified_diff_for_each_unformatted_file_changes_nothing_and_exits_1() {
    let scratch = Scratch::new();
    let messy = scratch.file("messy.papx", UNFORMATTED);
    let tidy = scratch.file("tidy.papx", FORMATTED);
    let out = pappaya(&[
        "fmt",
        "--check",
        messy.to_str().unwrap(),
        tidy.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), difference(&messy.display().to_string()));
    assert_eq!(text(&out.stderr), "");
    assert_eq!(fs::read_to_string(&messy).unwrap(), UNFORMATTED);
    let out = pappaya(&["fmt", "--check", tidy.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text(&out.stdout), "");
}

#[test]
fn fmt_rewrites_files_silently() {
    let scratch = Scratch::new();
    let messy = scratch.file("messy.papx", UNFORMATTED);
    let out = pappaya(&["fmt", messy.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text(&out.stdout), "");
    assert_eq!(text(&out.stderr), "");
    assert_eq!(fs::read_to_string(&messy).unwrap(), FORMATTED);
}

#[test]
fn a_folder_is_searched_for_strict_files_skipping_hidden_folders_and_target() {
    let scratch = Scratch::new();
    for folder in ["deep/er", ".hidden", "target"] {
        fs::create_dir_all(scratch.dir().join(folder)).unwrap();
    }
    let inside = scratch.file("deep/er/a.papx", UNFORMATTED);
    let hidden = scratch.file(".hidden/b.papx", UNFORMATTED);
    let built = scratch.file("target/c.papx", UNFORMATTED);
    let english = scratch.file("deep/d.pap", "Say 1.");
    let out = pappaya(&["fmt", scratch.dir().to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(fs::read_to_string(&inside).unwrap(), FORMATTED);
    for untouched in [hidden, built] {
        assert_eq!(fs::read_to_string(untouched).unwrap(), UNFORMATTED);
    }
    assert_eq!(fs::read_to_string(english).unwrap(), "Say 1.");
}

#[test]
fn a_file_that_does_not_parse_is_reported_and_left_alone() {
    let scratch = Scratch::new();
    let broken = scratch.file("broken.papx", "function main() { return 1 +; }");
    let out = pappaya(&["fmt", broken.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(3));
    assert!(
        text(&out.stderr).contains("P0001 (S2) expected a value, found `;`"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(
        fs::read_to_string(&broken).unwrap(),
        "function main() { return 1 +; }"
    );
}

#[test]
fn a_comment_is_the_same_p0009_in_check_run_fmt_and_fmt_stdin() {
    let scratch = Scratch::new();
    let source = "function main() {\n// why\n}\n";
    let file = scratch.file("noted.papx", source);
    let file_path = file.to_str().unwrap();
    let heading = |name: &str| format!("{name}:2:1: P0009 (S1) ");
    for args in [
        ["check", file_path].as_slice(),
        &["run", file_path],
        &["fmt", file_path],
        &["fmt", "--check", file_path],
    ] {
        let out = pappaya(args);
        assert_eq!(out.status.code(), Some(3), "{args:?}");
        assert!(
            text(&out.stderr).starts_with(&heading(file_path)),
            "{args:?}: {}",
            text(&out.stderr)
        );
    }
    let out = pappaya_with_input(&["fmt", "--stdin"], source);
    assert_eq!(out.status.code(), Some(3));
    assert!(
        text(&out.stderr).starts_with(&heading("<standard input>")),
        "{}",
        text(&out.stderr)
    );
    assert!(out.stdout.is_empty());
    assert_eq!(fs::read_to_string(&file).unwrap(), source);
}

#[test]
fn only_strict_files_are_formatted() {
    let scratch = Scratch::new();
    let english = scratch.file("story.pap", "Say 1.");
    let out = pappaya(&["fmt", english.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(64));
    assert!(text(&out.stderr).contains("`fmt` formats strict Pappaya files, which end in `.papx`"));
    let out = pappaya(&["fmt"]);
    assert_eq!(out.status.code(), Some(64));
}

#[test]
fn a_missing_file_exits_66() {
    let scratch = Scratch::new();
    let missing = scratch.dir().join("gone.papx");
    let out = pappaya(&["fmt", missing.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(66));
    assert!(text(&out.stderr).starts_with("pappaya: cannot read"));
}

#[test]
fn a_missing_folder_exits_66_with_the_system_error_and_the_other_files_are_still_formatted() {
    let scratch = Scratch::new();
    let missing = scratch.dir().join("gone");
    let messy = scratch.file("messy.papx", UNFORMATTED);
    let out = pappaya(&["fmt", missing.to_str().unwrap(), messy.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(66), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stderr),
        format!(
            "pappaya: cannot read {}: No such file or directory (os error 2)\n",
            missing.display()
        )
    );
    assert_eq!(fs::read_to_string(&messy).unwrap(), FORMATTED);
}

#[cfg(unix)]
#[test]
fn a_folder_under_a_folder_that_cannot_be_searched_exits_66_with_the_system_error() {
    if bypasses_permissions() {
        return;
    }
    let scratch = Scratch::new();
    fs::create_dir_all(scratch.dir().join("locked/sub")).unwrap();
    let inside = scratch.file("locked/sub/a.papx", UNFORMATTED);
    let messy = scratch.file("messy.papx", UNFORMATTED);
    let locked = scratch.dir().join("locked");
    let sub = locked.join("sub");
    set_mode(&locked, 0o600);
    let out = pappaya(&["fmt", sub.to_str().unwrap(), messy.to_str().unwrap()]);
    set_mode(&locked, 0o755);
    assert_eq!(out.status.code(), Some(66), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stderr),
        format!(
            "pappaya: cannot read {}: Permission denied (os error 13)\n",
            sub.display()
        )
    );
    assert_eq!(fs::read_to_string(&inside).unwrap(), UNFORMATTED);
    assert_eq!(fs::read_to_string(&messy).unwrap(), FORMATTED);
}

#[test]
fn stdin_is_formatted_to_stdout() {
    let out = pappaya_with_input(&["fmt", "--stdin"], UNFORMATTED);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text(&out.stdout), FORMATTED);
    let out = pappaya_with_input(&["fmt", "--stdin", "--check"], UNFORMATTED);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), display_difference("<standard input>"));
    let out = pappaya_with_input(&["fmt", "--stdin", "--check"], FORMATTED);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text(&out.stdout), "");
    let out = pappaya_with_input(&["fmt", "--stdin"], "function main( {");
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(text(&out.stdout), "");
}

#[test]
fn standard_input_check_prints_a_display_diff_on_a_pipe_its_controls_as_pictures() {
    let check = ["fmt", "--stdin", "--check"];
    for switches in [[("CLICOLOR_FORCE", "1"), ("NO_COLOR", "1")].as_slice(), &[]] {
        let out = pappaya_with_input_and_switches(&check, WITH_CONTROLS, switches);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
        let shown = text(&out.stdout);
        assert_eq!(
            shown,
            displayed_with_controls("<standard input>"),
            "{switches:?}"
        );
        assert!(!shown.contains(['\u{1b}', '\t']), "{shown:?}");
    }
    let forced = pappaya_with_input_and_switches(&check, WITH_CONTROLS, &[("CLICOLOR_FORCE", "1")]);
    assert_eq!(forced.status.code(), Some(1), "{}", text(&forced.stderr));
    assert!(
        text(&forced.stdout).contains("\x1b[31m-\u{2409}let s = \"a\u{241b}b\";\x1b[0m"),
        "{}",
        text(&forced.stdout)
    );
}

#[test]
fn standard_input_check_counts_lone_carriage_return_lines_as_check_does() {
    for end in ["\r", "\r\n"] {
        let source = format!("function main() {{{end}let a = 1;{end}}}{end}");
        let out = pappaya_with_input(&["fmt", "--stdin", "--check"], &source);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
        assert_eq!(
            text(&out.stdout),
            "--- <standard input>\n+++ <standard input> (formatted)\n@@ -1,3 +1,3 @@\n-function main() {\u{240d}\n-let a = 1;\u{240d}\n-}\u{240d}\n+function main() {\n+    let a = 1;\n+}\n",
            "{end:?}"
        );
    }
}

#[test]
fn a_piped_file_patch_is_plain_even_when_colour_is_forced_so_git_apply_replays_it() {
    let scratch = Scratch::new();
    scratch.file("messy.papx", UNFORMATTED);
    let diff = command::pappaya()
        .current_dir(scratch.dir())
        .env("CLICOLOR_FORCE", "1")
        .args(["fmt", "--check", "messy.papx"])
        .output()
        .unwrap();
    let patch = scratch.file("messy.diff", &text(&diff.stdout));
    assert!(git_apply(scratch.dir(), &patch, false).status.success());
    assert_eq!(
        fs::read_to_string(scratch.dir().join("messy.papx")).unwrap(),
        FORMATTED
    );
}

#[cfg(target_os = "macos")]
#[test]
fn a_diff_on_a_terminal_is_a_display_diff_coloured_unless_no_color_or_clicolor_zero_turns_it_off() {
    const SCRIPT_ECHOES_END_OF_INPUT: &str = "^D\u{8}\u{8}";
    let scratch = Scratch::new();
    let messy = scratch.file("messy.papx", UNFORMATTED);
    let lone_cr = scratch.file("cr.papx", "\r");
    let terminal_diff = |file: &Path, switches: &[(&str, &str)]| {
        let out = command::colourless(Command::new("script"))
            .env("TERM", "xterm-256color")
            .envs(switches.iter().copied())
            .args([
                "-q",
                "/dev/null",
                env!("CARGO_BIN_EXE_pappaya"),
                "fmt",
                "--check",
            ])
            .arg(file)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        text(&out.stdout)
    };
    let on_a_terminal = |switches: &[(&str, &str)]| terminal_diff(&messy, switches);
    let controls = scratch.file("controls.papx", WITH_CONTROLS);
    let as_shown = |out: String| {
        out.trim_start_matches(SCRIPT_ECHOES_END_OF_INPUT)
            .replace("\r\n", "\n")
    };
    let shown = as_shown(terminal_diff(&controls, &[("NO_COLOR", "1")]));
    assert_eq!(
        shown,
        displayed_with_controls(controls.to_str().unwrap()),
        "{shown:?}"
    );
    let from_standard_input = command::colourless(Command::new("script"))
        .env("TERM", "xterm-256color")
        .env("NO_COLOR", "1")
        .args([
            "-q",
            "/dev/null",
            "sh",
            "-c",
            "\"$0\" fmt --stdin --check < \"$1\"",
            env!("CARGO_BIN_EXE_pappaya"),
        ])
        .arg(&controls)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let shown = as_shown(text(&from_standard_input.stdout));
    assert_eq!(
        shown,
        displayed_with_controls("<standard input>"),
        "{shown:?}"
    );
    let emptied = terminal_diff(&lone_cr, &[("NO_COLOR", "1")]);
    let name = lone_cr.to_str().unwrap();
    assert_eq!(
        emptied.lines().next().map(|line| line
            .trim_start_matches(SCRIPT_ECHOES_END_OF_INPUT)
            .trim_end_matches('\r')),
        Some(format!("--- {name}").as_str()),
        "{emptied:?}"
    );
    assert!(emptied.contains("-\u{240d}"), "{emptied:?}");
    assert!(!emptied.contains("diff --git"), "{emptied:?}");
    let piped = command::pappaya()
        .args(["fmt", "--check"])
        .arg(&lone_cr)
        .output()
        .unwrap();
    assert_eq!(piped.status.code(), Some(1), "{}", text(&piped.stderr));
    let piped = text(&piped.stdout);
    assert_eq!(
        piped.lines().next(),
        Some(format!("diff --git {name} {name}").as_str()),
        "{piped:?}"
    );
    assert!(piped.contains("\n-\r\n"), "{piped:?}");
    let coloured = on_a_terminal(&[]);
    assert!(
        coloured.contains("\x1b[31m-function main()->Int"),
        "{coloured:?}"
    );
    assert!(
        coloured.contains("\x1b[32m+    return 1 + 2;\x1b[0m"),
        "{coloured:?}"
    );
    assert!(
        coloured.contains("\x1b[36m@@ -1 +1,3 @@\x1b[0m"),
        "{coloured:?}"
    );
    for switches in [&[("NO_COLOR", "1")][..], &[("CLICOLOR", "0")][..]] {
        let plain = on_a_terminal(switches);
        assert!(plain.contains("-function main()->Int"), "{plain:?}");
        assert!(!plain.contains('\x1b'), "{switches:?}: {plain:?}");
    }
    let forced = on_a_terminal(&[("CLICOLOR", "0"), ("CLICOLOR_FORCE", "1")]);
    assert!(
        forced.contains("\x1b[31m-function main()->Int"),
        "{forced:?}"
    );
}

fn git_apply(dir: &Path, patch: &Path, check: bool) -> Output {
    let mut git = Command::new("git");
    git.current_dir(dir)
        .env("LC_ALL", "C")
        .env_remove("LANGUAGE")
        .arg("apply");
    if check {
        git.arg("--check");
    }
    git.arg("-p0")
        .arg(patch)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[cfg(unix)]
#[test]
fn standard_input_that_cannot_be_read_exits_66_rather_than_formatting_nothing() {
    for args in [
        ["fmt", "--stdin"].as_slice(),
        &["fmt", "--stdin", "--check"],
    ] {
        let write_only = fs::OpenOptions::new()
            .write(true)
            .open("/dev/null")
            .unwrap();
        let out = command::pappaya()
            .args(args)
            .stdin(Stdio::from(write_only))
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(66), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert!(
            text(&out.stderr).starts_with("pappaya: cannot read standard input: "),
            "{}",
            text(&out.stderr)
        );
    }
    let empty = pappaya_with_input(&["fmt", "--stdin"], "");
    assert_eq!(empty.status.code(), Some(0), "{}", text(&empty.stderr));
    assert!(empty.stdout.is_empty());
}

#[test]
fn a_file_name_with_a_new_line_stays_on_one_line_of_the_report() {
    let scratch = Scratch::new();
    let missing = scratch.dir().join("two\nlines.papx");
    let file_path = missing.to_str().unwrap();
    for args in [
        ["check", file_path].as_slice(),
        &["run", file_path],
        &["fmt", file_path],
        &["fmt", "--check", file_path],
    ] {
        let out = pappaya(args);
        assert_eq!(out.status.code(), Some(66), "{args:?}");
        let report = text(&out.stderr);
        assert_eq!(report.lines().count(), 1, "{args:?}: {report:?}");
        assert!(report.contains("two\u{240a}lines.papx"), "{report:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_patch_replays_with_git_apply_only_when_no_path_has_a_dot_or_a_symbolic_link_component() {
    const OTHER: &str = "function main()->Int{return 2;}";
    const OTHER_FORMATTED: &str = "function main() -> Int {\n    return 2;\n}\n";
    let scratch = Scratch::new();
    let real = scratch.file("real.papx", UNFORMATTED);
    fs::create_dir(scratch.dir().join("sub")).unwrap();
    let other = scratch.file("sub/a.papx", OTHER);
    std::os::unix::fs::symlink("real.papx", scratch.dir().join("link.papx")).unwrap();
    fs::create_dir(scratch.dir().join("real")).unwrap();
    let behind_a_link = scratch.file("real/a.papx", UNFORMATTED);
    std::os::unix::fs::symlink("real", scratch.dir().join("link")).unwrap();
    let saved = scratch.dir().join("replay.diff");
    let diff_of = |operands: &[&str]| {
        let diff = command::pappaya()
            .current_dir(scratch.dir())
            .arg("fmt")
            .arg("--check")
            .args(operands)
            .output()
            .unwrap();
        assert_eq!(
            diff.status.code(),
            Some(1),
            "{operands:?}: {}",
            text(&diff.stderr)
        );
        fs::write(&saved, &diff.stdout).unwrap();
    };
    let absolute = real.to_str().unwrap();
    for (operand, code, refusal) in [
        (
            "link/a.papx",
            1,
            "error: affected file 'link/a.papx' is beyond a symbolic link\n".to_string(),
        ),
        (
            "link.papx",
            1,
            "error: patch failed: link.papx:1\nerror: link.papx: patch does not apply\n"
                .to_string(),
        ),
        (
            "./real.papx",
            128,
            "error: invalid path './real.papx'\n".to_string(),
        ),
        (
            "sub/../real.papx",
            128,
            "error: invalid path 'sub/../real.papx'\n".to_string(),
        ),
        (absolute, 128, format!("error: invalid path '{absolute}'\n")),
    ] {
        diff_of(&[operand]);
        let checked = git_apply(scratch.dir(), &saved, true);
        assert_eq!(checked.status.code(), Some(code), "{operand}");
        assert_eq!(text(&checked.stderr), refusal, "{operand}");
    }
    assert_eq!(fs::read_to_string(&real).unwrap(), UNFORMATTED);
    assert_eq!(fs::read_to_string(&behind_a_link).unwrap(), UNFORMATTED);
    diff_of(&["real/a.papx"]);
    let physical = git_apply(scratch.dir(), &saved, false);
    assert!(physical.status.success(), "{}", text(&physical.stderr));
    assert_eq!(
        fs::read_to_string(&behind_a_link).unwrap(),
        "function main() -> Int {\n    return 1 + 2;\n}\n"
    );
    diff_of(&["real.papx", "sub/a.papx"]);
    let applied = git_apply(scratch.dir(), &saved, false);
    assert!(applied.status.success(), "{}", text(&applied.stderr));
    assert_eq!(fs::read_to_string(&real).unwrap(), FORMATTED);
    assert_eq!(fs::read_to_string(&other).unwrap(), OTHER_FORMATTED);
}

#[test]
fn a_patch_to_a_pipe_that_empties_a_file_replays_as_a_change_not_a_deletion() {
    let scratch = Scratch::new();
    let lone_cr = scratch.file("cr1.papx", "\r");
    let blank = scratch.file("blank lines.papx", " \n\t\n");
    let other = scratch.file("other.papx", UNFORMATTED);
    let diff = command::pappaya()
        .current_dir(scratch.dir())
        .args([
            "fmt",
            "--check",
            "cr1.papx",
            "blank lines.papx",
            "other.papx",
        ])
        .output()
        .unwrap();
    assert_eq!(diff.status.code(), Some(1), "{}", text(&diff.stderr));
    let shown = text(&diff.stdout);
    for name in ["cr1.papx", "blank lines.papx"] {
        assert!(
            shown.contains(&format!(
                "diff --git {name} {name}\n--- {name}\n+++ {name}\t(formatted)\n"
            )),
            "{shown}"
        );
    }
    let saved = scratch.file("empty.diff", &shown);
    let summary = Command::new("git")
        .current_dir(scratch.dir())
        .env("LC_ALL", "C")
        .args(["apply", "--check", "--summary", "-p0"])
        .arg(&saved)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(summary.status.success(), "{}", text(&summary.stderr));
    assert_eq!(text(&summary.stdout), "");
    let applied = git_apply(scratch.dir(), &saved, false);
    assert!(applied.status.success(), "{}", text(&applied.stderr));
    for emptied in [&lone_cr, &blank] {
        assert_eq!(
            fs::metadata(emptied).unwrap().len(),
            0,
            "{}",
            emptied.display()
        );
    }
    assert_eq!(fs::read_to_string(&other).unwrap(), FORMATTED);
}

#[test]
fn a_stdin_diff_is_labelled_standard_input_and_git_apply_refuses_it() {
    let scratch = Scratch::new();
    let out = pappaya_with_input(&["fmt", "--stdin", "--check"], UNFORMATTED);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    let diff = text(&out.stdout);
    let mut lines = diff.lines();
    assert_eq!(lines.next(), Some("--- <standard input>"));
    assert_eq!(lines.next(), Some("+++ <standard input> (formatted)"));
    let saved = scratch.file("stdin.diff", &diff);
    let refused = git_apply(scratch.dir(), &saved, true);
    assert_eq!(refused.status.code(), Some(1));
    assert_eq!(
        text(&refused.stderr),
        "error: <standard input>: No such file or directory\n"
    );
}

#[test]
fn a_diff_for_a_name_with_a_quote_applies_with_git_apply() {
    let scratch = Scratch::new();
    let name = "say \"hi\".papx";
    scratch.file(name, UNFORMATTED);
    let diff = command::pappaya()
        .current_dir(scratch.dir())
        .args(["fmt", "--check", name])
        .output()
        .unwrap();
    assert!(
        text(&diff.stdout).starts_with("--- \"say \\\"hi\\\".papx\"\n"),
        "{}",
        text(&diff.stdout)
    );
    let patch = scratch.file("quoted.diff", &text(&diff.stdout));
    let applied = git_apply(scratch.dir(), &patch, false);
    assert!(applied.status.success(), "{}", text(&applied.stderr));
    assert_eq!(
        fs::read_to_string(scratch.dir().join(name)).unwrap(),
        FORMATTED
    );
}

#[cfg(unix)]
#[test]
fn formatting_keeps_the_extended_attributes_on_the_new_file() {
    use std::os::unix::fs::MetadataExt;
    let scratch = Scratch::new();
    let file = scratch.file("kept.papx", UNFORMATTED);
    match xattr::set(&file, "user.pappaya", b"keep") {
        Err(error) if error.kind() == std::io::ErrorKind::Unsupported => {
            eprintln!("skipped: this file system has no user extended attributes");
            return;
        }
        set => set.unwrap(),
    }
    let before = fs::metadata(&file).unwrap().ino();
    let out = command::pappaya().arg("fmt").arg(&file).output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(fs::read_to_string(&file).unwrap(), FORMATTED);
    assert_ne!(fs::metadata(&file).unwrap().ino(), before);
    assert_eq!(
        xattr::get(&file, "user.pappaya").unwrap().as_deref(),
        Some(&b"keep"[..])
    );
}

#[cfg(target_os = "macos")]
#[test]
fn formatting_keeps_a_resource_fork_of_100_000_bytes_whole() {
    let scratch = Scratch::new();
    let file = scratch.file("forked.papx", UNFORMATTED);
    let fork: Vec<u8> = (0..100_000u32).map(|i| (i * 7 % 251) as u8).collect();
    xattr::set(&file, "com.apple.ResourceFork", &fork).unwrap();
    let out = command::pappaya().arg("fmt").arg(&file).output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(fs::read_to_string(&file).unwrap(), FORMATTED);
    let read = std::process::Command::new("xattr")
        .args(["-px", "com.apple.ResourceFork"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(read.status.success(), "{}", text(&read.stderr));
    let kept: Vec<u8> = text(&read.stdout)
        .split_whitespace()
        .map(|pair| u8::from_str_radix(pair, 16).unwrap())
        .collect();
    assert_eq!(kept.len(), fork.len());
    assert!(kept == fork, "the fork changed");
}

#[cfg(target_os = "macos")]
#[test]
fn formatting_keeps_an_access_control_list_on_macos() {
    let scratch = Scratch::new();
    let file = scratch.file("listed.papx", UNFORMATTED);
    let added = std::process::Command::new("chmod")
        .args(["+a", "everyone allow readextattr"])
        .arg(&file)
        .status()
        .unwrap();
    assert!(added.success());
    let out = command::pappaya().arg("fmt").arg(&file).output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(fs::read_to_string(&file).unwrap(), FORMATTED);
    let listed = std::process::Command::new("/bin/ls")
        .arg("-le")
        .arg(&file)
        .output()
        .unwrap();
    assert!(
        text(&listed.stdout).contains("group:everyone allow readextattr"),
        "{}",
        text(&listed.stdout)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn formatting_keeps_an_inherited_access_control_entry_and_the_whole_list_on_macos() {
    let scratch = Scratch::new();
    let file = scratch.file("inherited.papx", UNFORMATTED);
    for (flag, entry) in [
        ("+ai", "everyone deny execute"),
        ("+a", "everyone allow readextattr"),
    ] {
        let added = std::process::Command::new("chmod")
            .args([flag, entry])
            .arg(&file)
            .status()
            .unwrap();
        assert!(added.success());
    }
    let access_list = || {
        let listed = std::process::Command::new("/bin/ls")
            .arg("-le")
            .arg(&file)
            .output()
            .unwrap();
        text(&listed.stdout)
            .lines()
            .skip(1)
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    let before = access_list();
    assert!(
        before
            .iter()
            .any(|entry| entry.contains("inherited deny execute")),
        "{before:?}"
    );
    let out = command::pappaya().arg("fmt").arg(&file).output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(fs::read_to_string(&file).unwrap(), FORMATTED);
    assert_eq!(access_list(), before);
}

#[test]
fn a_diff_for_a_name_beyond_ascii_quotes_every_such_byte_and_applies_with_git_apply() {
    let scratch = Scratch::new();
    for (name, quoted) in [
        (
            "n\u{85}\u{202e}.papx",
            "\"n\\302\\205\\342\\200\\256.papx\"",
        ),
        ("n\u{85}\u{e9}.papx", "\"n\\302\\205\\303\\251.papx\""),
    ] {
        scratch.file(name, UNFORMATTED);
        let diff = command::pappaya()
            .current_dir(scratch.dir())
            .args(["fmt", "--check", name])
            .output()
            .unwrap();
        assert!(
            text(&diff.stdout).starts_with(&format!("--- {quoted}\n+++ {quoted}\t(formatted)\n")),
            "{}",
            text(&diff.stdout)
        );
        assert!(diff.stdout.is_ascii(), "{}", text(&diff.stdout));
        let patch = scratch.file("non-ascii.diff", &text(&diff.stdout));
        let applied = git_apply(scratch.dir(), &patch, false);
        assert!(applied.status.success(), "{}", text(&applied.stderr));
        assert_eq!(
            fs::read_to_string(scratch.dir().join(name)).unwrap(),
            FORMATTED
        );
    }
}

#[test]
fn a_patch_quotes_a_name_beyond_ascii_in_its_headers_and_keeps_program_text_raw_in_its_hunk() {
    let scratch = Scratch::new();
    let name = "caf\u{e9}.papx";
    scratch.file(name, "function main()->String{return \"\u{e9}\";}");
    let diff = command::pappaya()
        .current_dir(scratch.dir())
        .args(["fmt", "--check", name])
        .output()
        .unwrap();
    let patch_text = text(&diff.stdout);
    let mut lines = patch_text.lines();
    assert_eq!(lines.next(), Some("--- \"caf\\303\\251.papx\""));
    assert_eq!(
        lines.next(),
        Some("+++ \"caf\\303\\251.papx\"\t(formatted)")
    );
    assert!(
        patch_text.contains("-function main()->String{return \"\u{e9}\";}\n"),
        "{patch_text}"
    );
    assert!(
        patch_text.contains("+    return \"\u{e9}\";\n"),
        "{patch_text}"
    );
    let patch = scratch.file("non-ascii-hunk.diff", &patch_text);
    let applied = git_apply(scratch.dir(), &patch, false);
    assert!(applied.status.success(), "{}", text(&applied.stderr));
    assert_eq!(
        fs::read_to_string(scratch.dir().join(name)).unwrap(),
        "function main() -> String {\n    return \"\u{e9}\";\n}\n"
    );
}

#[cfg(unix)]
#[test]
fn two_hard_links_to_one_file_get_one_diff_and_it_applies() {
    let scratch = Scratch::new();
    scratch.file("one.papx", UNFORMATTED);
    fs::hard_link(
        scratch.dir().join("one.papx"),
        scratch.dir().join("two.papx"),
    )
    .unwrap();
    let diff = command::pappaya()
        .current_dir(scratch.dir())
        .args(["fmt", "--check", "one.papx", "two.papx"])
        .output()
        .unwrap();
    assert_eq!(diff.status.code(), Some(1));
    assert_eq!(text(&diff.stdout), difference("one.papx"));
    let patch = scratch.file("links.diff", &text(&diff.stdout));
    assert!(git_apply(scratch.dir(), &patch, false).status.success());
    assert_eq!(
        fs::read_to_string(scratch.dir().join("one.papx")).unwrap(),
        FORMATTED
    );
    assert_eq!(
        fs::read_to_string(scratch.dir().join("two.papx")).unwrap(),
        UNFORMATTED
    );
    let again = command::pappaya()
        .current_dir(scratch.dir())
        .args(["fmt", "--check", "one.papx", "two.papx"])
        .output()
        .unwrap();
    assert_eq!(again.status.code(), Some(1));
    assert_eq!(text(&again.stdout), difference("two.papx"));
}

#[cfg(target_os = "macos")]
struct ReadOnlyVolume {
    mount: PathBuf,
    _scratch: Scratch,
}

#[cfg(target_os = "macos")]
impl ReadOnlyVolume {
    fn holding(files: &[(&str, &str)]) -> ReadOnlyVolume {
        let scratch = Scratch::new();
        let source = scratch.dir().join("source");
        fs::create_dir(&source).unwrap();
        for (name, body) in files {
            fs::write(source.join(name), body).unwrap();
        }
        let image = scratch.dir().join("volume.dmg");
        let mount = scratch.dir().join("mount");
        let made = Command::new("hdiutil")
            .args([
                "create",
                "-quiet",
                "-size",
                "1m",
                "-fs",
                "HFS+",
                "-srcfolder",
            ])
            .arg(&source)
            .arg(&image)
            .status()
            .unwrap();
        assert!(made.success());
        let attached = Command::new("hdiutil")
            .args(["attach", "-quiet", "-readonly", "-nobrowse", "-mountpoint"])
            .arg(&mount)
            .arg(&image)
            .status()
            .unwrap();
        assert!(attached.success());
        ReadOnlyVolume {
            mount,
            _scratch: scratch,
        }
    }
}

#[cfg(target_os = "macos")]
impl Drop for ReadOnlyVolume {
    fn drop(&mut self) {
        let _ = Command::new("hdiutil")
            .args(["detach", "-quiet", "-force"])
            .arg(&self.mount)
            .status();
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_file_on_a_read_only_volume_is_checked_and_only_a_needed_write_is_refused() {
    let volume = ReadOnlyVolume::holding(&[("clean.papx", FORMATTED), ("messy.papx", UNFORMATTED)]);
    let clean = volume.mount.join("clean.papx");
    let messy = volume.mount.join("messy.papx");
    let refused = fs::OpenOptions::new().read(true).write(true).open(&clean);
    assert_eq!(
        refused.unwrap_err().kind(),
        std::io::ErrorKind::ReadOnlyFilesystem
    );
    let run = |args: &[&Path]| {
        let out = command::pappaya().arg("fmt").args(args).output().unwrap();
        (out.status.code(), text(&out.stderr))
    };
    assert_eq!(run(&[Path::new("--check"), &clean]).0, Some(0));
    assert_eq!(run(&[Path::new("--check"), &messy]).0, Some(1));
    assert_eq!(run(&[&clean]).0, Some(0));
    let (code, report) = run(&[&messy]);
    assert_eq!(code, Some(73), "{report}");
    assert!(report.contains("Read-only file system"), "{report}");
    assert_eq!(fs::read_to_string(&messy).unwrap(), UNFORMATTED);
}

struct Measured {
    total: usize,
    changed: usize,
}

fn measured(root: &str) -> Measured {
    let programs = programs::programs_in(root, "papx");
    let changed = programs
        .iter()
        .filter(|path| {
            let source = fs::read_to_string(path).expect("readable program");
            format(&source).is_ok_and(|formatted| formatted != source)
        })
        .count();
    Measured {
        total: programs.len(),
        changed,
    }
}

#[test]
fn the_counts_in_the_design_doc_are_measured() {
    let guide = fs::read_to_string(repo_root().join("docs/guide/13-building-and-running.md"))
        .expect("the build guide");
    let programs = repo_programs();
    let parsed = programs
        .iter()
        .filter(|path| parse(&fs::read_to_string(path).expect("readable program")).is_ok())
        .count();
    let refused = programs.len() - parsed;
    let mut claims = vec![
        format!(
            "all {parsed} strict programs in `conformance`, `examples` and `spec/english-conformance` that parse (the other {refused} are cases the parser must refuse)"
        ),
        format!("it reports the {refused} programs the parser must refuse"),
    ];
    for (root, kind) in [
        ("conformance", "conformance programs"),
        ("examples", "examples"),
        (
            "spec/english-conformance",
            "strict programs in the English cases",
        ),
    ] {
        let Measured { total, changed } = measured(root);
        claims.push(format!("{changed} of {total} {kind}"));
    }
    for claim in claims {
        assert!(guide.contains(&claim), "the build guide must say {claim:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_written_exits_73_and_stays_as_it_was() {
    if bypasses_permissions() {
        return;
    }
    let scratch = Scratch::new();
    let locked = scratch.file("locked.papx", UNFORMATTED);
    set_mode(&locked, 0o444);
    let out = pappaya(&["fmt", locked.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(73), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).starts_with("pappaya: cannot write"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(fs::read_to_string(&locked).unwrap(), UNFORMATTED);
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_listed_exits_66_and_the_rest_is_still_formatted() {
    if bypasses_permissions() {
        return;
    }
    let scratch = Scratch::new();
    fs::create_dir_all(scratch.dir().join("shut")).unwrap();
    let open = scratch.file("open.papx", UNFORMATTED);
    let shut = scratch.dir().join("shut");
    set_mode(&shut, 0o000);
    let out = pappaya(&["fmt", scratch.dir().to_str().unwrap()]);
    set_mode(&shut, 0o755);
    assert_eq!(out.status.code(), Some(66), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).starts_with(&format!("pappaya: cannot list {}", shut.display())),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(fs::read_to_string(open).unwrap(), FORMATTED);
}

#[cfg(unix)]
#[test]
fn a_folder_that_refuses_the_temporary_file_leaves_the_file_whole_and_nothing_beside_it() {
    if bypasses_permissions() {
        return;
    }
    let scratch = Scratch::new();
    fs::create_dir_all(scratch.dir().join("shut")).unwrap();
    let file = scratch.file("shut/messy.papx", UNFORMATTED);
    set_mode(&scratch.dir().join("shut"), 0o555);
    let out = pappaya(&["fmt", file.to_str().unwrap()]);
    set_mode(&scratch.dir().join("shut"), 0o755);
    assert_eq!(out.status.code(), Some(73), "{}", text(&out.stderr));
    assert_eq!(fs::read_to_string(&file).unwrap(), UNFORMATTED);
    let beside: Vec<_> = fs::read_dir(scratch.dir().join("shut")).unwrap().collect();
    assert_eq!(beside.len(), 1);
}

#[cfg(unix)]
#[test]
fn a_rewrite_keeps_the_files_permissions_and_a_symlink_stays_a_symlink() {
    let scratch = Scratch::new();
    let real = scratch.file("real.papx", UNFORMATTED);
    set_mode(&real, 0o640);
    let link = scratch.dir().join("link.papx");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let out = pappaya(&["fmt", link.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&real).unwrap(), FORMATTED);
    let mode = std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&real).unwrap().permissions());
    assert_eq!(mode & 0o777, 0o640);
}

#[cfg(unix)]
#[test]
fn a_folder_search_follows_no_symlink_and_formats_only_regular_files() {
    let scratch = Scratch::new();
    for folder in ["project", "elsewhere"] {
        fs::create_dir_all(scratch.dir().join(folder)).unwrap();
    }
    let outside = scratch.file("elsewhere/far.papx", UNFORMATTED);
    let inside = scratch.file("project/near.papx", UNFORMATTED);
    std::os::unix::fs::symlink(
        scratch.dir().join("elsewhere"),
        scratch.dir().join("project/vendor"),
    )
    .unwrap();
    std::os::unix::fs::symlink(&outside, scratch.dir().join("project/linked.papx")).unwrap();
    std::os::unix::fs::symlink(
        scratch.dir().join("project"),
        scratch.dir().join("project/cycle"),
    )
    .unwrap();
    let pipe = scratch.dir().join("project/pipe.papx");
    assert!(
        Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap()
            .success()
    );
    let out = pappaya(&[
        "fmt",
        "--check",
        scratch.dir().join("project").to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("near.papx"));
    assert!(!text(&out.stdout).contains("far.papx"));
    assert!(!text(&out.stdout).contains("linked.papx"));
    let out = pappaya(&["fmt", scratch.dir().join("project").to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(fs::read_to_string(inside).unwrap(), FORMATTED);
    assert_eq!(fs::read_to_string(outside).unwrap(), UNFORMATTED);
    let out = pappaya(&["fmt", pipe.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(66));
    assert!(
        text(&out.stderr).contains("not a regular file"),
        "{}",
        text(&out.stderr)
    );
}

#[cfg(unix)]
#[test]
fn stdin_output_that_cannot_be_written_exits_74() {
    let scratch = Scratch::new();
    let input = scratch.file("input.papx", UNFORMATTED);
    for check in [&[][..], &["--check"][..]] {
        let out = bounded::output(bounded::started(
            command::colourless(Command::new("sh"))
                .arg("-c")
                .arg("input=$1; shift; exec \"$0\" fmt --stdin \"$@\" < \"$input\" 1</dev/null")
                .arg(env!("CARGO_BIN_EXE_pappaya"))
                .arg(&input)
                .args(check)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
        ));
        assert_eq!(
            out.status.code(),
            Some(74),
            "{check:?}: {}",
            text(&out.stderr)
        );
        assert!(text(&out.stderr).starts_with("pappaya: cannot write standard output"));
    }
}

#[cfg(unix)]
#[test]
fn check_reports_a_broken_pipe_once_and_stops() {
    let scratch = Scratch::new();
    let first = scratch.file("a.papx", UNFORMATTED);
    let second = scratch.file("b.papx", UNFORMATTED);
    let reader_closed = scratch.dir().join("reader-closed");
    let status = scratch.dir().join("status");
    let out = bounded::output(bounded::started(
        command::colourless(Command::new("sh"))
            .args([
                "-c",
                "mkfifo \"$3\"; \
                 { read _ < \"$3\"; \"$0\" fmt --check \"$1\" \"$2\"; echo $? > \"$4\"; } \
                 | { exec <&-; echo > \"$3\"; }",
                env!("CARGO_BIN_EXE_pappaya"),
            ])
            .arg(&first)
            .arg(&second)
            .arg(&reader_closed)
            .arg(&status)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    ));
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        fs::read_to_string(&status).unwrap(),
        "74\n",
        "{}",
        text(&out.stderr)
    );
    assert_eq!(
        text(&out.stderr),
        "pappaya: cannot write standard output: Broken pipe (os error 32)\n"
    );
    assert_eq!(fs::read_to_string(&first).unwrap(), UNFORMATTED);
    assert_eq!(fs::read_to_string(&second).unwrap(), UNFORMATTED);
}

#[test]
fn a_diff_for_a_name_with_a_space_replays_on_that_file_and_not_on_a_file_named_by_its_first_word() {
    let scratch = Scratch::new();
    let first_word = scratch.file("my", UNFORMATTED);
    let spaced = scratch.file("my file.papx", UNFORMATTED);
    let diff = command::pappaya()
        .current_dir(scratch.dir())
        .args(["fmt", "--check", "my file.papx"])
        .output()
        .unwrap();
    assert_eq!(diff.status.code(), Some(1), "{}", text(&diff.stderr));
    let patch = scratch.file("space.diff", &text(&diff.stdout));
    let applied = git_apply(scratch.dir(), &patch, false);
    assert!(applied.status.success(), "{}", text(&applied.stderr));
    assert_eq!(fs::read_to_string(&first_word).unwrap(), UNFORMATTED);
    assert_eq!(fs::read_to_string(&spaced).unwrap(), FORMATTED);
}

#[cfg(unix)]
fn nested_ifs(depth: usize) -> String {
    format!(
        "function main() {{ {}{} }}",
        "if true { ".repeat(depth),
        "} ".repeat(depth)
    )
}

#[cfg(unix)]
#[test]
fn a_write_that_fails_part_way_leaves_the_file_as_it_was_whatever_the_signal_setting() {
    for (name, prelude) in [("ignored", "trap '' XFSZ; "), ("default", "")] {
        let scratch = Scratch::new();
        let original = nested_ifs(30);
        let file = scratch.file("deep.papx", &original);
        assert!(original.len() < 512);
        assert!(format(&original).unwrap().len() > 2048);
        let out = command::colourless(Command::new("sh"))
            .arg("-c")
            .arg(format!("{prelude}ulimit -f 1; exec \"$0\" fmt \"$1\""))
            .arg(env!("CARGO_BIN_EXE_pappaya"))
            .arg(&file)
            .output()
            .unwrap();
        let report = text(&out.stderr);
        assert_eq!(out.status.code(), Some(73), "{name}: {report}");
        assert!(
            report.contains("File too large") && report.contains("the file is left as it was"),
            "{name}: {report}"
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), original, "{name}");
        assert_eq!(fs::read_dir(scratch.dir()).unwrap().count(), 1, "{name}");
    }
}

#[cfg(unix)]
#[test]
fn a_file_larger_than_a_file_size_limit_that_formats_smaller_than_it_is_rewritten() {
    let original = format!("function main(){{}}{}\n", " ".repeat(9_000));
    let scratch = Scratch::new();
    let file = scratch.file("wide.papx", &original);
    let out = command::colourless(Command::new("sh"))
        .arg("-c")
        .arg("ulimit -f 1; exec \"$0\" fmt \"$1\"")
        .arg(env!("CARGO_BIN_EXE_pappaya"))
        .arg(&file)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(fs::read_to_string(&file).unwrap(), "function main() {}\n");
    assert_eq!(fs::read_dir(scratch.dir()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn a_temporary_file_too_large_for_a_file_size_limit_is_removed_and_the_file_left_as_it_was() {
    let original = format!("{}{}", nested_ifs(30), " ".repeat(600));
    assert!(original.len() > 512);
    let scratch = Scratch::new();
    let file = scratch.file("deep.papx", &original);
    let out = command::colourless(Command::new("sh"))
        .arg("-c")
        .arg("ulimit -f 1; exec \"$0\" fmt \"$1\"")
        .arg(env!("CARGO_BIN_EXE_pappaya"))
        .arg(&file)
        .output()
        .unwrap();
    let report = text(&out.stderr);
    assert_eq!(out.status.code(), Some(73), "{report}");
    assert!(
        report.starts_with("pappaya: cannot write") && report.contains("File too large"),
        "{report}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), original);
    assert_eq!(fs::read_dir(scratch.dir()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn a_report_cut_short_by_a_file_size_limit_ends_fmt_by_the_signal_rather_than_in_silence() {
    let scratch = Scratch::new();
    fs::create_dir(scratch.dir().join("bad")).unwrap();
    for n in 0..40 {
        scratch.file(
            &format!("bad/f{n:02}.papx"),
            "function main() -> Int { return 1 }",
        );
    }
    let out = command::colourless(Command::new("sh"))
        .current_dir(scratch.dir())
        .arg("-c")
        .arg("ulimit -f 1; exec \"$0\" fmt bad 2> report")
        .arg(env!("CARGO_BIN_EXE_pappaya"))
        .output()
        .unwrap();
    assert!(fs::metadata(scratch.dir().join("report")).unwrap().len() >= 512);
    assert_eq!(out.status.signal(), Some(libc::SIGXFSZ));
}

#[cfg(unix)]
#[test]
fn a_file_size_limit_on_standard_output_ends_check_and_stdin_by_the_signal_or_exits_74_once_it_is_ignored()
 {
    let original = nested_ifs(30);
    assert!(format(&original).unwrap().len() > 2048);
    for (name, prelude) in [("ignored", "trap '' XFSZ; "), ("default", "")] {
        let scratch = Scratch::new();
        let file = scratch.file("deep.papx", &original);
        for (mode, run) in [
            ("check", "exec \"$0\" fmt --check \"$1\" > \"$2\""),
            ("stdin", "exec \"$0\" fmt --stdin < \"$1\" > \"$2\""),
        ] {
            let out = bounded::output(bounded::started(
                command::colourless(Command::new("sh"))
                    .arg("-c")
                    .arg(format!("{prelude}ulimit -f 1; {run}"))
                    .arg(env!("CARGO_BIN_EXE_pappaya"))
                    .arg(&file)
                    .arg(scratch.dir().join("out"))
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped()),
            ));
            let report = text(&out.stderr);
            if name == "ignored" {
                assert_eq!(out.status.code(), Some(74), "{name} {mode}: {report}");
                assert!(
                    report.starts_with("pappaya: cannot write standard output")
                        && report.contains("File too large"),
                    "{name} {mode}: {report}"
                );
            } else {
                assert_eq!(
                    out.status.signal(),
                    Some(libc::SIGXFSZ),
                    "{name} {mode}: {report}"
                );
            }
            assert_eq!(
                fs::read_to_string(&file).unwrap(),
                original,
                "{name} {mode}"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn a_rewrite_gives_the_named_file_a_new_inode_so_another_hard_link_keeps_the_old_text() {
    use std::os::unix::fs::MetadataExt;
    let scratch = Scratch::new();
    let file = scratch.file("one.papx", UNFORMATTED);
    let link = scratch.dir().join("two.papx");
    fs::hard_link(&file, &link).unwrap();
    let before = fs::metadata(&file).unwrap().ino();
    let out = pappaya(&["fmt", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_ne!(fs::metadata(&file).unwrap().ino(), before);
    assert_eq!(fs::read_to_string(&file).unwrap(), FORMATTED);
    assert_eq!(fs::read_to_string(&link).unwrap(), UNFORMATTED);
    assert_eq!(fs::read_dir(scratch.dir()).unwrap().count(), 2);
}

#[cfg(unix)]
#[test]
fn a_plain_run_over_a_folder_formats_every_name_of_a_hard_linked_file() {
    let scratch = Scratch::new();
    let file = scratch.file("one.papx", UNFORMATTED);
    fs::hard_link(&file, scratch.dir().join("two.papx")).unwrap();
    let out = pappaya(&["fmt", scratch.dir().to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    for name in ["one.papx", "two.papx"] {
        assert_eq!(
            fs::read_to_string(scratch.dir().join(name)).unwrap(),
            FORMATTED,
            "{name}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_read_only_file_that_is_already_formatted_is_fine() {
    let scratch = Scratch::new();
    let file = scratch.file("tidy.papx", FORMATTED);
    set_mode(&file, 0o444);
    let out = pappaya(&["fmt", file.to_str().unwrap()]);
    set_mode(&file, 0o644);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
}

#[cfg(unix)]
#[test]
fn a_file_named_three_ways_is_formatted_once_and_its_diff_still_applies() {
    let scratch = Scratch::new();
    fs::create_dir_all(scratch.dir().join("folder")).unwrap();
    scratch.file("folder/messy.papx", UNFORMATTED);
    let diff = command::pappaya()
        .current_dir(scratch.dir())
        .args([
            "fmt",
            "--check",
            "folder/messy.papx",
            "folder",
            "./folder/messy.papx",
        ])
        .output()
        .unwrap();
    assert_eq!(diff.status.code(), Some(1), "{}", text(&diff.stderr));
    assert_eq!(
        text(&diff.stdout).matches("\n@@ ").count(),
        1,
        "{}",
        text(&diff.stdout)
    );
    let patch = scratch.file("messy.diff", &text(&diff.stdout));
    let applied = git_apply(scratch.dir(), &patch, false);
    assert!(applied.status.success(), "{}", text(&applied.stdout));
    assert_eq!(
        fs::read_to_string(scratch.dir().join("folder/messy.papx")).unwrap(),
        FORMATTED
    );
}

#[test]
fn a_tab_or_a_unicode_line_separator_in_a_file_name_is_shown_with_a_picture_in_every_command() {
    let scratch = Scratch::new();
    for (separator, picture) in [
        ('\t', '\u{2409}'),
        ('\u{2028}', '\u{2424}'),
        ('\u{2029}', '\u{00b6}'),
    ] {
        let name = format!("no{separator}such.papx");
        for args in [
            ["check", &name].as_slice(),
            &["run", &name],
            &["fmt", &name],
            &["fmt", "--check", &name],
        ] {
            let out = command::pappaya()
                .current_dir(scratch.dir())
                .args(args)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(66), "{args:?}");
            assert_eq!(
                text(&out.stderr),
                format!(
                    "pappaya: cannot read no{picture}such.papx: No such file or directory (os error 2)\n"
                ),
                "{args:?}"
            );
        }
    }
}

#[test]
fn a_file_operand_with_a_trailing_slash_or_dot_is_unreadable_and_untouched() {
    let scratch = Scratch::new();
    let file = scratch.file("messy.papx", UNFORMATTED);
    for suffix in ["/", "/."] {
        let operand = format!("{}{suffix}", file.to_str().unwrap());
        for args in [["fmt", "--check", &operand].as_slice(), &["fmt", &operand]] {
            let out = pappaya(args);
            assert_eq!(out.status.code(), Some(66), "{args:?}");
            assert!(out.stdout.is_empty(), "{args:?}");
            assert!(
                text(&out.stderr).ends_with(": Not a directory (os error 20)\n"),
                "{args:?}: {}",
                text(&out.stderr)
            );
            assert_eq!(fs::read_to_string(&file).unwrap(), UNFORMATTED, "{args:?}");
        }
    }
    assert_eq!(fs::read_dir(scratch.dir()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn a_tidy_file_in_a_folder_that_can_only_be_searched_formats_with_no_write() {
    if bypasses_permissions() {
        return;
    }
    let scratch = Scratch::new();
    let folder = scratch.dir().join("search-only");
    fs::create_dir(&folder).unwrap();
    let file = folder.join("ok.papx");
    fs::write(&file, FORMATTED).unwrap();
    set_mode(&folder, 0o111);
    let outs: Vec<Output> = [["fmt", "--check"].as_slice(), &["fmt"]]
        .iter()
        .map(|args| command::pappaya().args(*args).arg(&file).output().unwrap())
        .collect();
    set_mode(&folder, 0o755);
    for out in outs {
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        assert!(out.stdout.is_empty() && out.stderr.is_empty());
    }
    assert_eq!(fs::read_to_string(&file).unwrap(), FORMATTED);
}

#[test]
fn a_standard_output_closed_before_start_discards_the_result_with_no_error() {
    let scratch = Scratch::new();
    let input = scratch.file("input.papx", UNFORMATTED);
    for (args, status) in [
        ("fmt --stdin < \"$1\"", 0),
        ("fmt --stdin --check < \"$1\"", 1),
        ("fmt --check \"$1\"", 1),
    ] {
        let out = command::colourless(Command::new("sh"))
            .arg("-c")
            .arg(format!("exec \"$0\" {args} >&-"))
            .arg(env!("CARGO_BIN_EXE_pappaya"))
            .arg(&input)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(status), "{args}");
        assert_eq!(text(&out.stderr), "", "{args}");
    }
    assert_eq!(fs::read_to_string(&input).unwrap(), UNFORMATTED);
}

const NAMES_WITH_A_SEPARATOR: [(&str, &str); 3] = [
    ("a\tb.papx", "a\u{2409}b.papx"),
    ("a\u{2028}b.papx", "a\u{2424}b.papx"),
    ("a\u{2029}b.papx", "a\u{00b6}b.papx"),
];

fn breaks_a_unicode_line(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

#[test]
fn a_piped_diff_quotes_a_name_with_a_separator_on_one_line_and_applies_to_that_exact_file() {
    for (name, _) in NAMES_WITH_A_SEPARATOR {
        let scratch = Scratch::new();
        let file = scratch.file(name, UNFORMATTED);
        let diff = command::pappaya()
            .current_dir(scratch.dir())
            .args(["fmt", "--check", name])
            .output()
            .unwrap();
        assert_eq!(diff.status.code(), Some(1), "{}", text(&diff.stderr));
        let patch = text(&diff.stdout);
        let mut lines = patch.split('\n');
        for header in [lines.next().unwrap(), lines.next().unwrap()] {
            assert!(
                header.starts_with("--- \"") || header.starts_with("+++ \""),
                "{header:?}"
            );
            assert!(!header.chars().any(breaks_a_unicode_line), "{header:?}");
        }
        let saved = scratch.dir().join("separator.diff");
        fs::write(&saved, &diff.stdout).unwrap();
        let applied = git_apply(scratch.dir(), &saved, false);
        assert!(
            applied.status.success(),
            "{name:?}: {}",
            text(&applied.stderr)
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), FORMATTED, "{name:?}");
        assert_eq!(fs::read_dir(scratch.dir()).unwrap().count(), 2, "{name:?}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn stock_macos_patch_reads_a_quoted_name_literally_and_cannot_apply_it() {
    for (name, _) in NAMES_WITH_A_SEPARATOR {
        let scratch = Scratch::new();
        let file = scratch.file(name, UNFORMATTED);
        let diff = command::pappaya()
            .current_dir(scratch.dir())
            .args(["fmt", "--check", name])
            .output()
            .unwrap();
        let saved = scratch.dir().join("separator.diff");
        fs::write(&saved, &diff.stdout).unwrap();
        let patched = Command::new("/usr/bin/patch")
            .current_dir(scratch.dir())
            .args(["-p0", "-f", "-i"])
            .arg(&saved)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(!patched.status.success(), "{name:?}");
        assert!(
            text(&patched.stdout).contains("No file to patch"),
            "{name:?}: {}",
            text(&patched.stdout)
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), UNFORMATTED, "{name:?}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_diff_on_a_terminal_pictures_a_name_with_a_separator_on_one_line() {
    for (name, picture) in NAMES_WITH_A_SEPARATOR {
        let scratch = Scratch::new();
        scratch.file(name, UNFORMATTED);
        let out = command::colourless(Command::new("script"))
            .current_dir(scratch.dir())
            .env("TERM", "xterm-256color")
            .env("NO_COLOR", "1")
            .args([
                "-q",
                "/dev/null",
                env!("CARGO_BIN_EXE_pappaya"),
                "fmt",
                "--check",
                name,
            ])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let shown = text(&out.stdout);
        let diff = &shown[shown.find("--- ").expect("a diff header")..];
        let mut lines = diff.split("\r\n");
        assert_eq!(
            lines.next(),
            Some(format!("--- {picture}").as_str()),
            "{shown:?}"
        );
        assert_eq!(
            lines.next(),
            Some(format!("+++ {picture} (formatted)").as_str()),
            "{shown:?}"
        );
        assert!(!shown.contains(['\u{2028}', '\u{2029}']), "{shown:?}");
    }
}

#[test]
fn a_diff_for_a_name_that_is_not_utf8_applies_where_the_filesystem_keeps_the_bytes() {
    use std::os::unix::ffi::OsStrExt;
    let scratch = Scratch::new();
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9.papx");
    if fs::write(scratch.dir().join(name), UNFORMATTED).is_err()
        || !fs::read_dir(scratch.dir())
            .unwrap()
            .any(|entry| entry.unwrap().file_name() == name)
    {
        return;
    }
    let diff = command::pappaya()
        .current_dir(scratch.dir())
        .arg("fmt")
        .arg("--check")
        .arg(name)
        .output()
        .unwrap();
    assert_eq!(diff.status.code(), Some(1), "{}", text(&diff.stderr));
    assert!(
        diff.stdout
            .starts_with(b"--- \"caf\\351.papx\"\n+++ \"caf\\351.papx\"\t(formatted)\n"),
        "{}",
        text(&diff.stdout)
    );
    let patch = scratch.dir().join("not-utf8.diff");
    fs::write(&patch, &diff.stdout).unwrap();
    let applied = git_apply(scratch.dir(), &patch, false);
    assert!(applied.status.success(), "{}", text(&applied.stderr));
    assert_eq!(
        fs::read_to_string(scratch.dir().join(name)).unwrap(),
        FORMATTED
    );
}
