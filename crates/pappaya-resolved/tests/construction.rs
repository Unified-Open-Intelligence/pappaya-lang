use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository root")
}

fn is_a_cargo_cache(dir: &Path) -> bool {
    fs::read_to_string(dir.join("CACHEDIR.TAG"))
        .is_ok_and(|tag| tag.starts_with("Signature: 8a477f597d28d172789f06886806bc55"))
}

fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot list {}: {e}", dir.display()))
        .map(|entry| entry.expect("a folder entry").path())
        .collect();
    entries.sort();
    for path in entries {
        let own = fs::symlink_metadata(&path).expect("an entry's own metadata");
        if own.is_dir() && !is_a_cargo_cache(&path) {
            rust_files(&path, found);
        } else if own.is_file() && path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
}

fn builds_a_program(source: &str) -> bool {
    let continues_a_name = |c: char| c.is_alphanumeric() || c == '_';
    source.match_indices("Program").any(|(at, word)| {
        let before = source[..at].chars().next_back();
        let rest = source[at + word.len()..].trim_start();
        let Some(rest) = rest.strip_prefix("::") else {
            return false;
        };
        let Some(after) = rest.trim_start().strip_prefix("new") else {
            return false;
        };
        !before.is_some_and(continues_a_name) && !after.starts_with(continues_a_name)
    })
}

fn in_a_tests_folder(relative: &Path) -> bool {
    relative
        .components()
        .any(|part| part.as_os_str() == "tests")
}

#[test]
fn program_new_is_written_outside_tests_only_in_the_checker_source() {
    let root = repo_root();
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    let builders: Vec<String> = files
        .iter()
        .filter_map(|path| {
            let relative = path.strip_prefix(&root).unwrap_or(path);
            let source = fs::read_to_string(path).expect("readable source");
            (builds_a_program(&source) && !in_a_tests_folder(relative))
                .then(|| relative.display().to_string())
        })
        .collect();
    assert_eq!(builders, ["crates/pappaya-check/src/lib.rs"]);
}

#[test]
fn the_scan_finds_program_new_written_with_any_whitespace() {
    for builds in [
        "Program::new(functions, entry, io_error)",
        "resolved::Program::new(a, b, c)",
        "Program :: new (a, b, c)",
        "let make = Program::new;",
        "Program::\nnew(a, b, c)",
    ] {
        assert!(builds_a_program(builds), "{builds:?}");
    }
    for does_not in [
        "MyProgram::new(a)",
        "Program::new_from(a)",
        "Program::functions(&p)",
        "program.new()",
        "Program",
        "use pappaya_resolved::Program as Built; Built::new(a, b, c)",
        "<Program>::new(a, b, c)",
    ] {
        assert!(!builds_a_program(does_not), "{does_not:?}");
    }
}

#[test]
fn only_files_outside_tests_folders_are_held_to_the_rule() {
    assert!(in_a_tests_folder(Path::new(
        "crates/pappaya-check/tests/resolved.rs"
    )));
    assert!(!in_a_tests_folder(Path::new(
        "crates/pappaya-interp/src/eval.rs"
    )));
    assert!(!in_a_tests_folder(Path::new(
        "crates/pappaya-cli/src/testsuite.rs"
    )));
}
