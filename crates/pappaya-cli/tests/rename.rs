mod command;
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{Scratch, text};
use pappaya_check::resolved::Handle;
use pappaya_cli::conformance::Workspace;
use pappaya_interp::{Host, SystemHost};
use pappaya_rust::build::CACHE_VARIABLE;

const PROGRAM: &str = "function main(args: List[String], fs: Fs) -> Result[Unit, IoError] {
    return rename_file(fs, args[0], args[1]);
}
";

const NOT_UTF8: &[u8] = &[0xff, 0xfe, 0x00, b'x', 0x80];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Entry {
    File(Vec<u8>),
    Folder,
    Link(PathBuf),
}

type Tree = BTreeMap<PathBuf, Entry>;

#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    status: Option<i32>,
    stdout: String,
    stderr: String,
    tree: Tree,
}

struct Program {
    _folder: Scratch,
    source: PathBuf,
    binary: PathBuf,
}

impl Program {
    fn built() -> Program {
        let folder = Scratch::new();
        let source = folder.file("rename.papx", PROGRAM);
        let binary = folder.dir().join("rename");
        let built = command::pappaya()
            .env(
                CACHE_VARIABLE,
                Path::new(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache"),
            )
            .arg("build")
            .arg(&source)
            .arg("-o")
            .arg(&binary)
            .output()
            .expect("pappaya build starts");
        assert!(built.status.success(), "{}", text(&built.stderr));
        Program {
            _folder: folder,
            source,
            binary,
        }
    }
}

fn tree(folder: &Path) -> Tree {
    let mut found = Tree::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in fs::read_dir(&current).expect("a folder the test made") {
            let entry_path = entry.expect("an entry").path();
            let name = entry_path
                .strip_prefix(folder)
                .expect("inside the folder")
                .to_path_buf();
            let kind = fs::symlink_metadata(&entry_path).expect("an entry's kind");
            if kind.file_type().is_symlink() {
                let target = fs::read_link(&entry_path).expect("a link's target");
                found.insert(name, Entry::Link(target));
            } else if kind.is_dir() {
                found.insert(name, Entry::Folder);
                pending.push(entry_path);
            } else {
                found.insert(name, Entry::File(fs::read(&entry_path).expect("a file")));
            }
        }
    }
    found
}

fn outcome(mut command: Command, folder: &Path, from: &str, to: &str) -> Outcome {
    let output = command
        .current_dir(folder)
        .arg(from)
        .arg(to)
        .output()
        .expect("the program starts");
    Outcome {
        status: output.status.code(),
        stdout: text(&output.stdout),
        stderr: text(&output.stderr),
        tree: tree(folder),
    }
}

fn both_engines(
    program: &Program,
    set_up: impl Fn(&Path),
    from: &str,
    to: &str,
    after: impl Fn(&Path),
) -> (Outcome, Outcome) {
    let interpreted = Scratch::new();
    set_up(interpreted.dir());
    let mut run = command::pappaya();
    run.arg("run").arg(&program.source);
    let ran = outcome(run, interpreted.dir(), from, to);
    after(interpreted.dir());
    let native = Scratch::new();
    set_up(native.dir());
    let built = outcome(Command::new(&program.binary), native.dir(), from, to);
    after(native.dir());
    (ran, built)
}

fn renamed(program: &Program, set_up: impl Fn(&Path), from: &str, to: &str) -> Outcome {
    let (ran, built) = both_engines(program, set_up, from, to, |_| {});
    assert_eq!(ran, built, "pappaya run and the built program differ");
    ran
}

fn before(set_up: &impl Fn(&Path)) -> Tree {
    let folder = Scratch::new();
    set_up(folder.dir());
    tree(folder.dir())
}

fn file(folder: &Path, name: &str, bytes: &[u8]) {
    let file_path = folder.join(name);
    if let Some(parent) = file_path.parent() {
        fs::create_dir_all(parent).expect("a folder for the file");
    }
    fs::write(file_path, bytes).expect("a file the test makes");
}

fn folder(within: &Path, name: &str) {
    fs::create_dir_all(within.join(name)).expect("a folder the test makes");
}

fn failure(option: &str, path: &str) -> String {
    format!("error: IoError.{option}({path:?})\n")
}

fn assert_refused(
    program: &Program,
    set_up: impl Fn(&Path),
    from: &str,
    to: &str,
    option: &str,
    path: &str,
) {
    let unchanged = before(&set_up);
    let outcome = renamed(program, set_up, from, to);
    assert_eq!(
        (
            outcome.status,
            outcome.stderr.as_str(),
            outcome.stdout.as_str()
        ),
        (Some(1), failure(option, path).as_str(), ""),
        "{from} to {to}"
    );
    assert_eq!(outcome.tree, unchanged, "{from} to {to} changed the folder");
}

#[test]
fn a_rename_keeps_bytes_that_are_not_text_and_the_source_is_gone() {
    let program = Program::built();
    let outcome = renamed(
        &program,
        |dir| file(dir, "a.bin", NOT_UTF8),
        "a.bin",
        "b.bin",
    );
    assert_eq!(
        (
            outcome.status,
            outcome.stdout.as_str(),
            outcome.stderr.as_str()
        ),
        (Some(0), "", "")
    );
    let left: Tree = [(PathBuf::from("b.bin"), Entry::File(NOT_UTF8.to_vec()))].into();
    assert_eq!(outcome.tree, left);
}

#[test]
fn a_rename_into_another_folder_moves_the_file() {
    let program = Program::built();
    let outcome = renamed(
        &program,
        |dir| {
            file(dir, "a.txt", b"hi");
            folder(dir, "kept");
        },
        "a.txt",
        "kept/b.txt",
    );
    assert_eq!(outcome.status, Some(0));
    let left: Tree = [
        (PathBuf::from("kept"), Entry::Folder),
        (PathBuf::from("kept/b.txt"), Entry::File(b"hi".to_vec())),
    ]
    .into();
    assert_eq!(outcome.tree, left);
}

#[test]
fn a_destination_file_or_folder_is_never_replaced() {
    let program = Program::built();
    assert_refused(
        &program,
        |dir| {
            file(dir, "a.txt", b"a");
            file(dir, "b.txt", b"b");
        },
        "a.txt",
        "b.txt",
        "Failed",
        "b.txt",
    );
    assert_refused(
        &program,
        |dir| {
            file(dir, "a.txt", b"a");
            folder(dir, "b");
        },
        "a.txt",
        "b",
        "Failed",
        "b",
    );
    assert_refused(
        &program,
        |dir| file(dir, "a.txt", b"a"),
        "a.txt",
        "a.txt",
        "Failed",
        "a.txt",
    );
}

#[test]
fn a_missing_source_a_source_folder_and_a_missing_destination_folder_are_refused() {
    let program = Program::built();
    assert_refused(&program, |_| {}, "a.txt", "b.txt", "NotFound", "a.txt");
    assert_refused(&program, |_| {}, "", "b.txt", "NotFound", "");
    assert_refused(&program, |dir| folder(dir, "a"), "a", "b", "Failed", "a");
    assert_refused(
        &program,
        |dir| file(dir, "a.txt", b"a"),
        "a.txt",
        "no/b.txt",
        "NotFound",
        "no/b.txt",
    );
}

#[cfg(unix)]
#[test]
fn a_link_is_not_a_regular_file_so_it_is_not_moved() {
    let program = Program::built();
    assert_refused(
        &program,
        |dir| {
            file(dir, "a.txt", b"a");
            std::os::unix::fs::symlink("a.txt", dir.join("link.txt")).expect("a link");
        },
        "link.txt",
        "b.txt",
        "Failed",
        "link.txt",
    );
}

#[test]
fn when_two_things_are_wrong_the_first_that_applies_wins() {
    let program = Program::built();
    assert_refused(
        &program,
        |dir| file(dir, "b.txt", b"b"),
        "a.txt",
        "b.txt",
        "NotFound",
        "a.txt",
    );
    assert_refused(&program, |_| {}, "a.txt", "no/b.txt", "NotFound", "a.txt");
    assert_refused(
        &program,
        |dir| {
            folder(dir, "a");
            file(dir, "b.txt", b"b");
        },
        "a",
        "b.txt",
        "Failed",
        "a",
    );
}

#[cfg(unix)]
fn lock(folder: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(folder, fs::Permissions::from_mode(mode)).expect("a folder's mode");
}

#[cfg(unix)]
fn permission_is_enforced() -> bool {
    let probe = Scratch::new();
    let locked = probe.dir().join("locked");
    folder(probe.dir(), "locked");
    lock(&locked, 0o555);
    let enforced = fs::write(locked.join("probe"), "").is_err();
    lock(&locked, 0o755);
    enforced
}

#[cfg(unix)]
#[test]
fn a_refused_permission_changes_nothing_and_comes_after_the_destination_checks() {
    if !permission_is_enforced() {
        println!("not run: this user writes into a read-only folder, so no refusal can be made");
        return;
    }
    let program = Program::built();
    let locked_source = |dir: &Path| {
        file(dir, "locked/a.txt", b"a");
        lock(&dir.join("locked"), 0o555);
    };
    let unlock = |dir: &Path| lock(&dir.join("locked"), 0o755);
    for (extra, to, option, path) in [
        (None, "b.txt", "Denied", "locked/a.txt"),
        (Some("b.txt"), "b.txt", "Failed", "b.txt"),
        (None, "no/b.txt", "NotFound", "no/b.txt"),
    ] {
        let set_up = |dir: &Path| {
            if let Some(name) = extra {
                file(dir, name, b"b");
            }
            locked_source(dir);
        };
        let unchanged = {
            let folder = Scratch::new();
            set_up(folder.dir());
            let found = tree(folder.dir());
            unlock(folder.dir());
            found
        };
        let (ran, built) = both_engines(&program, set_up, "locked/a.txt", to, unlock);
        assert_eq!(ran, built, "pappaya run and the built program differ");
        assert_eq!(
            (ran.status, ran.stderr.as_str()),
            (Some(1), failure(option, path).as_str()),
            "locked/a.txt to {to}"
        );
        assert_eq!(
            ran.tree, unchanged,
            "locked/a.txt to {to} changed the folder"
        );
    }
}

fn case_sensitive(folder: &Path) -> bool {
    file(folder, "A", b"upper");
    file(folder, "a", b"lower");
    let sensitive = fs::read(folder.join("A")).expect("the probe") == b"upper";
    fs::remove_file(folder.join("A")).expect("the probe removed");
    if sensitive {
        fs::remove_file(folder.join("a")).expect("the probe removed");
    }
    sensitive
}

#[test]
fn a_rename_that_changes_only_letter_case_follows_the_file_system() {
    let program = Program::built();
    let probe = Scratch::new();
    let set_up = |dir: &Path| file(dir, "Note.txt", b"n");
    if case_sensitive(probe.dir()) {
        let outcome = renamed(&program, set_up, "Note.txt", "note.txt");
        assert_eq!(outcome.status, Some(0));
        let left: Tree = [(PathBuf::from("note.txt"), Entry::File(b"n".to_vec()))].into();
        assert_eq!(outcome.tree, left);
    } else {
        assert_refused(
            &program, set_up, "Note.txt", "note.txt", "Failed", "note.txt",
        );
    }
}

#[cfg(unix)]
fn device(folder: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(folder).ok().map(|found| found.dev())
}

#[cfg(unix)]
fn writable_folder_in(root: &Path) -> Option<Workspace> {
    Workspace::create_in(root).ok()
}

#[cfg(unix)]
#[test]
fn a_move_across_devices_is_refused_and_changes_nothing() {
    let roots = [
        std::env::temp_dir(),
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")),
        PathBuf::from("/dev/shm"),
        PathBuf::from("/tmp"),
        PathBuf::from("/var/tmp"),
    ];
    let Some(home) = writable_folder_in(&roots[0]) else {
        println!("not run: no writable temporary folder");
        return;
    };
    let away = roots[1..].iter().find_map(|root| {
        (device(root).is_some() && device(root) != device(home.folder()))
            .then(|| writable_folder_in(root))
            .flatten()
    });
    let Some(away) = away else {
        println!("not run: no two writable folders on different devices");
        return;
    };
    let program = Program::built();
    let target = away.folder().join("b.txt");
    let target = target.to_str().expect("a UTF-8 path").to_string();
    for engine in ["run", "built"] {
        let source = home.folder().join(engine);
        file(&source, "a.txt", b"a");
        let unchanged = (tree(home.folder()), tree(away.folder()));
        let command = match engine {
            "run" => {
                let mut run = command::pappaya();
                run.arg("run").arg(&program.source);
                run
            }
            _ => Command::new(&program.binary),
        };
        let outcome = outcome(command, &source, "a.txt", &target);
        assert_eq!(
            (outcome.status, outcome.stderr.as_str()),
            (Some(1), failure("Failed", "a.txt").as_str()),
            "{engine}"
        );
        assert_eq!(
            (tree(home.folder()), tree(away.folder())),
            unchanged,
            "{engine}"
        );
    }
}

const ROUNDS: usize = 100;
const LINK_PROBE: usize = 70_000;

type Rename = fn(&Path) -> Result<(), String>;

fn interpreted(folder: &Path) -> Result<(), String> {
    SystemHost::new(Vec::new())
        .working_in(folder.to_path_buf())
        .rename_file(Handle::Fs, "a.txt", "b.txt")
        .map_err(|(failure, path)| format!("{failure:?} {path:?}"))
}

fn native(folder: &Path) -> Result<(), String> {
    pappaya_rt::move_file(&folder.join("a.txt"), &folder.join("b.txt"))
        .map_err(|(failure, path)| format!("{failure:?} {path:?}"))
}

fn racing<T: Send + 'static>(
    rename: Rename,
    folder: &Path,
    racer: impl FnOnce(PathBuf) -> T + Send + 'static,
) -> (Result<(), String>, T) {
    let racing_in = folder.to_path_buf();
    let racer = std::thread::spawn(move || racer(racing_in));
    let renamed = rename(folder);
    (renamed, racer.join().expect("the racer ends"))
}

fn read(folder: &Path, name: &str) -> Option<Vec<u8>> {
    fs::read(folder.join(name)).ok()
}

#[test]
fn a_destination_made_while_renaming_is_never_replaced_in_either_engine() {
    for rename in [interpreted as Rename, native] {
        for _ in 0..ROUNDS {
            let scratch = Scratch::new();
            file(scratch.dir(), "a.txt", b"source");
            let (renamed, made) = racing(rename, scratch.dir(), |folder| {
                fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(folder.join("b.txt"))
                    .and_then(|mut made| std::io::Write::write_all(&mut made, b"racer"))
                    .is_ok()
            });
            let left = (read(scratch.dir(), "a.txt"), read(scratch.dir(), "b.txt"));
            match renamed {
                Ok(()) => assert_eq!((made, left), (false, (None, Some(b"source".to_vec())))),
                Err(refused) => assert_eq!(
                    (refused.as_str(), made, left),
                    (
                        "Failed To",
                        true,
                        (Some(b"source".to_vec()), Some(b"racer".to_vec()))
                    )
                ),
            }
        }
    }
}

#[test]
fn a_source_removed_while_renaming_is_not_found_at_the_source_in_either_engine() {
    for rename in [interpreted as Rename, native] {
        for _ in 0..ROUNDS {
            let scratch = Scratch::new();
            file(scratch.dir(), "a.txt", b"source");
            let (renamed, removed) = racing(rename, scratch.dir(), |folder| {
                fs::remove_file(folder.join("a.txt")).is_ok()
            });
            let left = (read(scratch.dir(), "a.txt"), read(scratch.dir(), "b.txt"));
            match renamed {
                Ok(()) => assert_eq!((removed, left), (false, (None, Some(b"source".to_vec())))),
                Err(refused) => assert_eq!(
                    (refused.as_str(), removed, left),
                    ("NotFound From", true, (None, None))
                ),
            }
        }
    }
}

#[test]
fn a_file_that_cannot_be_hard_linked_still_renames_in_both_engines() {
    if !cfg!(target_os = "linux") {
        println!("not run: only a Linux file system is probed for a link limit");
        return;
    }
    let scratch = Scratch::new();
    let dir = scratch.dir();
    file(dir, "a.txt", b"a");
    folder(dir, "links");
    let refused = (0..LINK_PROBE)
        .any(|n| fs::hard_link(dir.join("a.txt"), dir.join("links").join(n.to_string())).is_err());
    if !refused {
        println!("not run: this file system took {LINK_PROBE} links to one file");
        return;
    }
    assert!(fs::hard_link(dir.join("a.txt"), dir.join("c.txt")).is_err());
    let program = Program::built();
    let mut run = command::pappaya();
    run.arg("run").arg(&program.source);
    let there = outcome_status(run, dir, "a.txt", "b.txt");
    let back = outcome_status(Command::new(&program.binary), dir, "b.txt", "a.txt");
    assert_eq!((there, back), (Some(0), Some(0)));
    assert_eq!(
        (read(dir, "a.txt"), read(dir, "b.txt")),
        (Some(b"a".to_vec()), None)
    );
}

fn outcome_status(mut command: Command, folder: &Path, from: &str, to: &str) -> Option<i32> {
    command
        .current_dir(folder)
        .arg(from)
        .arg(to)
        .status()
        .expect("the program starts")
        .code()
}
