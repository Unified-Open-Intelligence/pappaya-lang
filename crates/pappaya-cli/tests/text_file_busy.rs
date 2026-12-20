#![cfg(unix)]

mod executable;
mod runnable;

use pappaya_cli::conformance::Workspace;
use std::fs;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::process::Command;
use std::thread;

const WORKERS: usize = 8;
const SCRIPTS_PER_WORKER: usize = 100;
const COPIES_PER_WORKER: usize = 100;
const ANY_PROGRAM: &str = "#!/bin/sh\nexit 0\n";
const MASKED_FOLDER: &str = "PAPPAYA_TEST_MASKED_FOLDER";
const UMASK_TEST: &str = "a_copy_keeps_its_original_s_mode_under_a_umask_that_masks_execute_bits";
const EXECUTE_MASKING_UMASK: &str = "0111";

fn started_at_once(program: &Path) {
    let started = Command::new(program).status();
    assert!(
        started.as_ref().is_ok_and(|status| status.success()),
        "{} did not run: {started:?}",
        program.display()
    );
}

fn mode(file: &Path) -> u32 {
    fs::metadata(file)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", file.display()))
        .permissions()
        .mode()
        & 0o777
}

#[test]
fn a_script_starts_at_once_while_other_threads_start_processes() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    thread::scope(|scope| {
        for worker in 0..WORKERS {
            let folder = workspace.folder();
            scope.spawn(move || {
                for run in 0..SCRIPTS_PER_WORKER {
                    let script = folder.join(format!("{worker}-{run}"));
                    executable::write(&script, ANY_PROGRAM);
                    started_at_once(&script);
                }
            });
        }
    });
}

#[test]
fn a_copy_starts_at_once_while_other_threads_copy_and_start_processes() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    let original = workspace.folder().join("original");
    executable::write(&original, ANY_PROGRAM);
    thread::scope(|scope| {
        for worker in 0..WORKERS {
            let (folder, original) = (workspace.folder(), &original);
            scope.spawn(move || {
                for run in 0..COPIES_PER_WORKER {
                    let copy = folder.join(format!("copy-{worker}-{run}"));
                    runnable::copy(original, &copy).expect("the copy is made");
                    started_at_once(&copy);
                }
            });
        }
    });
}

#[test]
fn a_copy_of_a_missing_file_is_an_error_and_leaves_no_file() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    let nothing = workspace.folder().join("copy-of-nothing");
    assert!(runnable::copy(&workspace.folder().join("missing"), &nothing).is_err());
    assert!(!nothing.exists());
}

fn copied_and_started_under_this_umask(folder: &Path) {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o777)
        .open(folder.join("probe"))
        .expect("a probe made under this umask");
    let copy = folder.join("copy");
    runnable::copy(&folder.join("original"), &copy).expect("the copy is made");
    started_at_once(&copy);
}

fn run_again_under_an_execute_masking_umask() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    let folder = workspace.folder();
    executable::write(&folder.join("original"), ANY_PROGRAM);
    let again = Command::new("/bin/sh")
        .args(["-c", "umask \"$1\" && exec \"$0\" --exact \"$2\""])
        .arg(std::env::current_exe().expect("this test binary"))
        .args([EXECUTE_MASKING_UMASK, UMASK_TEST])
        .env(MASKED_FOLDER, folder)
        .output()
        .expect("this test binary starts again");
    assert!(
        again.status.success(),
        "{}{}",
        String::from_utf8_lossy(&again.stdout),
        String::from_utf8_lossy(&again.stderr)
    );
    assert_eq!(
        ["probe", "copy", "original"].map(|name| mode(&folder.join(name))),
        [0o666, 0o755, 0o755]
    );
}

#[test]
fn a_copy_keeps_its_original_s_mode_under_a_umask_that_masks_execute_bits() {
    match std::env::var_os(MASKED_FOLDER) {
        Some(folder) => copied_and_started_under_this_umask(Path::new(&folder)),
        None => run_again_under_an_execute_masking_umask(),
    }
}
