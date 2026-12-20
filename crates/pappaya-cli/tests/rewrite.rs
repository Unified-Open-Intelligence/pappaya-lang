#![cfg(unix)]

mod common;
mod mode;

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use common::{Scratch, text};
use mode::{bypasses_permissions, set_mode};
use pappaya_cli::fmt::search;
use pappaya_cli::rewrite::{Refusal, open};

const OLD: &str = "function main()->Int{return 1;}";
const NEW: &str = "function main() -> Int {\n    return 1;\n}\n";

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn found_in(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    search(folder, &mut found);
    found
}

#[test]
fn a_change_replaces_the_file_whole_by_rename_keeping_its_permission_bits() {
    let scratch = Scratch::new();
    let file = scratch.file("f.papx", OLD);
    set_mode(&file, 0o640);
    let before = fs::metadata(&file).unwrap().ino();
    open(&file).unwrap().replace(NEW).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), NEW);
    let after = fs::metadata(&file).unwrap();
    assert_ne!(after.ino(), before);
    assert_eq!(after.permissions().mode() & 0o7777, 0o640);
    assert_eq!(names_in(scratch.dir()), ["f.papx"]);
}

#[test]
fn a_file_the_user_cannot_write_is_left_as_it_was_with_nothing_beside_it() {
    if bypasses_permissions() {
        return;
    }
    let scratch = Scratch::new();
    let file = scratch.file("f.papx", OLD);
    set_mode(&file, 0o444);
    let failure = open(&file).unwrap().replace(NEW).unwrap_err();
    assert!(
        failure
            .to_string()
            .ends_with("(os error 13); the file is left as it was"),
        "{failure}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), OLD);
    assert_eq!(names_in(scratch.dir()), ["f.papx"]);
}

#[test]
fn a_folder_that_will_not_take_the_temporary_file_leaves_the_file_as_it_was() {
    if bypasses_permissions() {
        return;
    }
    let scratch = Scratch::new();
    let folder = scratch.dir().join("shut");
    fs::create_dir(&folder).unwrap();
    let file = folder.join("f.papx");
    fs::write(&file, OLD).unwrap();
    set_mode(&folder, 0o555);
    let failure = open(&file).unwrap().replace(NEW);
    set_mode(&folder, 0o755);
    let failure = failure.unwrap_err().to_string();
    assert!(
        failure.starts_with("cannot make a temporary file beside it: ")
            && failure.ends_with("; the file is left as it was"),
        "{failure}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), OLD);
    assert_eq!(names_in(&folder), ["f.papx"]);
}

#[test]
fn a_file_opened_to_check_needs_no_write_permission() {
    if bypasses_permissions() {
        return;
    }
    let scratch = Scratch::new();
    let file = scratch.file("f.papx", OLD);
    set_mode(&file, 0o444);
    assert_eq!(open(&file).unwrap().text(), OLD);
}

#[test]
fn a_folder_text_that_is_not_utf8_and_a_missing_file_are_refused_by_name() {
    let scratch = Scratch::new();
    let refused = open(scratch.dir()).unwrap_err();
    assert!(matches!(refused, Refusal::NotRegular), "{refused:?}");
    let bytes = scratch.dir().join("bytes.papx");
    fs::write(&bytes, b"function \xff").unwrap();
    let refused = open(&bytes).unwrap_err();
    assert!(matches!(refused, Refusal::NotUtf8), "{refused:?}");
    let missing = open(&scratch.dir().join("missing.papx")).unwrap_err();
    assert!(
        matches!(&missing, Refusal::Unreadable(error) if error.kind() == std::io::ErrorKind::NotFound),
        "{missing:?}"
    );
}

#[test]
fn a_named_pipe_is_refused_without_waiting_for_a_writer() {
    let scratch = Scratch::new();
    let file_path = scratch.dir().join("a.papx");
    let made = std::process::Command::new("mkfifo")
        .arg(&file_path)
        .status()
        .unwrap();
    assert!(made.success());
    let (sent, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sent.send(open(&file_path).map(|_| ()));
    });
    let refused = received
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("open returns without waiting for a writer")
        .unwrap_err();
    assert!(matches!(refused, Refusal::NotRegular), "{refused:?}");
}

#[test]
fn the_search_follows_no_symbolic_link_to_a_file_or_a_folder() {
    let scratch = Scratch::new();
    let inside = scratch.dir().join("inside");
    fs::create_dir_all(inside.join("real")).unwrap();
    fs::write(inside.join("real/a.papx"), OLD).unwrap();
    let outside = scratch.dir().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("b.papx"), OLD).unwrap();
    std::os::unix::fs::symlink(&outside, inside.join("folder-link")).unwrap();
    std::os::unix::fs::symlink(outside.join("b.papx"), inside.join("file-link.papx")).unwrap();
    std::os::unix::fs::symlink(inside.join("real"), inside.join("inner-link")).unwrap();
    assert_eq!(found_in(&inside), [inside.join("real/a.papx")]);
}

#[test]
fn the_permission_probe_agrees_with_the_user_id() {
    let id = std::process::Command::new("id").arg("-u").output().unwrap();
    let root = text(&id.stdout).trim() == "0";
    assert_eq!(bypasses_permissions(), root);
}
