use std::path::PathBuf;
use std::process::{Command, Output};

const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const CHECKED_ROOTS: [&str; 4] = ["crates", "spec", "conformance", "examples"];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn git(args: &[&str]) -> Output {
    Command::new("git")
        .current_dir(repo_root())
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("git does not start: {e}"))
}

fn passes(what: &str, output: &Output) {
    assert!(
        output.status.success(),
        "{what} failed:\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn no_whitespace_errors_in_the_code_or_the_changes() {
    passes("git diff --check", &git(&["diff", "--check"]));
    passes(
        "git diff --check --cached",
        &git(&["diff", "--check", "--cached"]),
    );
    let mut args = vec!["diff", "--check", EMPTY_TREE, "--"];
    args.extend(CHECKED_ROOTS);
    passes("git diff --check over the code", &git(&args));
    let mut untracked = vec!["ls-files", "--others", "--exclude-standard", "--"];
    untracked.extend(CHECKED_ROOTS);
    let listed = git(&untracked);
    passes("git ls-files", &listed);
    for file in String::from_utf8_lossy(&listed.stdout).lines() {
        let output = git(&["diff", "--no-index", "--check", "/dev/null", file]);
        assert!(
            output.stdout.is_empty(),
            "git diff --check on the new file {file}:\n{}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
}
