use std::fs;
use std::process::Command;

fn main() {
    let files = Command::new("git")
        .args(["ls-files", "-z"])
        .output()
        .expect("git ls-files starts");
    assert!(files.status.success(), "git ls-files failed");
    let paths = std::str::from_utf8(&files.stdout).expect("UTF-8 manifest paths");
    assert!(
        paths
            .split_terminator('\0')
            .any(|path| path == "Cargo.toml")
    );
    let mut selected = Vec::new();
    for path in manifest_paths(paths) {
        let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        if private_package(&text) {
            selected.push(path);
        }
    }
    for path in selected {
        print!("{path}\0");
    }
}

fn manifest_paths(paths: &str) -> impl Iterator<Item = &str> {
    paths
        .split_terminator('\0')
        .filter(|path| *path == "Cargo.toml" || path.ends_with("/Cargo.toml"))
}

#[test]
fn a_literal_git_pathspec_cannot_hide_nested_packages() {
    let paths = "Cargo.toml\0a child/next/Cargo.toml\0bin/Cargo.toml.bak\0xCargo.toml\0";
    assert_eq!(
        manifest_paths(paths).collect::<Vec<_>>(),
        ["Cargo.toml", "a child/next/Cargo.toml"]
    );
}

fn private_package(text: &str) -> bool {
    let manifest: toml::Table = text.parse().expect("a valid Cargo manifest");
    manifest
        .get("package")
        .and_then(|p| p.get("metadata"))
        .and_then(|m| m.get("pappaya"))
        .and_then(|m| m.get("private"))
        .is_some_and(|flag| {
            flag.as_bool()
                .expect("package.metadata.pappaya.private must be a boolean")
        })
}

#[test]
fn only_private_packages_opt_into_the_additional_checks() {
    assert!(private_package("[package.metadata.pappaya]\nprivate=true"));
    assert!(private_package(
        "[package]\nmetadata.pappaya.private = true"
    ));
    assert!(!private_package(
        "[package.metadata.pappaya]\nprivate=false"
    ));
    assert!(!private_package(
        "[workspace.metadata.pappaya]\nprivate=true"
    ));
    assert!(!private_package("[package]\nname='public'"));
    assert!(
        std::panic::catch_unwind(|| private_package("[package.metadata.pappaya]\nprivate='true'"))
            .is_err()
    );
}
