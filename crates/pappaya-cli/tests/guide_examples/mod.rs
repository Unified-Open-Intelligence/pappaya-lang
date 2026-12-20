use crate::root::repo_root;
pub use pappaya_fixtures::guide::*;
use std::process::Command;

pub fn checkout_ignores_case() -> bool {
    Command::new("git")
        .current_dir(repo_root())
        .args(["config", "--bool", "core.ignorecase"])
        .output()
        .is_ok_and(|found| found.stdout.trim_ascii() == b"true")
}

pub fn all_examples() -> Vec<Example> {
    examples_in(&repo_root().join(GUIDE), checkout_ignores_case())
        .unwrap_or_else(|e| panic!("the guide is malformed: {e}"))
}
