mod bounded;
mod command;
mod common;
mod programs;
mod root;

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{Scratch, text};
use pappaya_rust::build::{CACHE_VARIABLE, RUSTC_VARIABLE};
use programs::programs_in;
use root::repo_root;

const VALID: &str = "function main() {}\n";
const UNFORMATTED: &str = "function main(){}\n";
const UNPARSED: &str = "function main( {\n";
const REFUSED: &str = "function main() {\n    let x: Int = \"a\";\n}\n";
const REFUSED_ENGLISH: &str = "Start the total at 0.\nFor each number from 1 to 10:\n1. Add the number to the totl.\nSay the total.\n";
const PRINTS: &str = "function main(out: Stdout) {\n    print(out, \"hello\");\n}\n";

#[derive(Clone, Copy)]
enum Access {
    Writable,
    ReadOnly,
}

struct Ran {
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Ran {
    fn seen(&self) -> (Option<i32>, &str, &str) {
        (self.status, &self.stdout, &self.stderr)
    }
}

fn cache() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache")
}

fn pappaya_in(folder: &Path, args: &[&str]) -> Command {
    let mut pappaya = command::pappaya();
    pappaya.current_dir(folder).args(args);
    pappaya
}

fn opened(file_name: &Path, access: Access) -> File {
    fs::write(file_name, "").expect("an empty file for the stream");
    match access {
        Access::Writable => File::options().write(true).open(file_name),
        Access::ReadOnly => File::open(file_name),
    }
    .expect("the stream's file opens")
}

fn run(mut pappaya: Command, stdout: Access, stderr: Access) -> Ran {
    let streams = Scratch::new();
    let stdout_file = streams.dir().join("stdout.txt");
    let stderr_file = streams.dir().join("stderr.txt");
    let finished = bounded::output(bounded::started(
        pappaya
            .stdin(Stdio::null())
            .stdout(opened(&stdout_file, stdout))
            .stderr(opened(&stderr_file, stderr)),
    ));
    let written = |file_name: &Path| text(&fs::read(file_name).expect("the stream's file"));
    Ran {
        status: finished.status.code(),
        stdout: written(&stdout_file),
        stderr: written(&stderr_file),
    }
}

#[test]
fn check_json_that_cannot_be_written_exits_74() {
    let scratch = Scratch::new();
    scratch.file("valid.papx", VALID);
    let check = || pappaya_in(scratch.dir(), &["check", "--json", "valid.papx"]);
    let written = run(check(), Access::Writable, Access::Writable);
    assert_eq!(written.seen(), (Some(0), "{\"diagnostics\":[]}\n", ""));
    let unwritten = run(check(), Access::ReadOnly, Access::Writable);
    assert_eq!(unwritten.seen(), (Some(74), "", ""));
}

#[test]
fn a_refusal_that_cannot_be_written_exits_74() {
    let scratch = Scratch::new();
    scratch.file("refused.papx", REFUSED);
    scratch.file("refused.pap", REFUSED_ENGLISH);
    let check = |file: &str| pappaya_in(scratch.dir(), &["check", file]);
    let written = run(check("refused.papx"), Access::Writable, Access::Writable);
    assert_eq!(written.status, Some(3), "{}", written.stderr);
    assert!(
        written.stderr.contains(" E0100 (R1) "),
        "{}",
        written.stderr
    );
    let english = run(check("refused.pap"), Access::Writable, Access::Writable);
    assert_eq!(english.status, Some(3), "{}", english.stderr);
    assert!(
        english.stderr.starts_with("G0005 (E4) "),
        "{}",
        english.stderr
    );
    for file in ["refused.papx", "refused.pap"] {
        let unwritten = run(check(file), Access::Writable, Access::ReadOnly);
        assert_eq!(unwritten.seen(), (Some(74), "", ""), "{file}");
    }
}

#[test]
fn a_check_that_writes_nothing_keeps_its_status_with_both_streams_read_only() {
    let scratch = Scratch::new();
    scratch.file("valid.papx", VALID);
    let silent = run(
        pappaya_in(scratch.dir(), &["check", "valid.papx"]),
        Access::ReadOnly,
        Access::ReadOnly,
    );
    assert_eq!(silent.seen(), (Some(0), "", ""));
}

#[test]
fn run_keeps_the_status_of_a_program_that_started() {
    let scratch = Scratch::new();
    scratch.file("prints.papx", PRINTS);
    let ran = run(
        pappaya_in(scratch.dir(), &["run", "prints.papx"]),
        Access::ReadOnly,
        Access::Writable,
    );
    assert_eq!(ran.status, Some(2), "{}", ran.stderr);
    assert_eq!(ran.stdout, "");
    assert!(ran.stderr.contains(" R0005 (R18) "), "{}", ran.stderr);
}

#[test]
fn run_of_a_program_that_does_not_check_exits_74_when_its_refusal_cannot_be_written() {
    let scratch = Scratch::new();
    scratch.file("refused.papx", REFUSED);
    scratch.file("refused.pap", REFUSED_ENGLISH);
    for file in ["refused.papx", "refused.pap"] {
        let refuse = || pappaya_in(scratch.dir(), &["run", file]);
        let written = run(refuse(), Access::Writable, Access::Writable);
        assert_eq!(written.status, Some(3), "{file}: {}", written.stderr);
        assert!(!written.stderr.is_empty(), "{file}");
        let unwritten = run(refuse(), Access::Writable, Access::ReadOnly);
        assert_eq!(unwritten.seen(), (Some(74), "", ""), "{file}");
    }
}

#[test]
fn build_exits_74_when_its_failure_cannot_be_written_and_0_when_it_writes_nothing() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", PRINTS);
    let without_rustc = || {
        let mut build = pappaya_in(
            scratch.dir(),
            &["build", "greet.papx", "--allow-other-rustc"],
        );
        build
            .env(CACHE_VARIABLE, cache())
            .env(RUSTC_VARIABLE, scratch.dir().join("no-such-rustc"));
        build
    };
    let said = run(without_rustc(), Access::Writable, Access::Writable);
    assert_eq!(said.status, Some(69), "{}", said.stderr);
    assert!(!said.stderr.is_empty());
    let unsaid = run(without_rustc(), Access::Writable, Access::ReadOnly);
    assert_eq!(unsaid.seen(), (Some(74), "", ""));
    let mut build = pappaya_in(scratch.dir(), &["build", "greet.papx"]);
    build.env(CACHE_VARIABLE, cache());
    let built = run(build, Access::ReadOnly, Access::ReadOnly);
    assert_eq!(built.seen(), (Some(0), "", ""));
    let binary = scratch
        .dir()
        .join("greet")
        .with_extension(std::env::consts::EXE_EXTENSION);
    assert!(binary.is_file(), "{}", binary.display());
}

#[test]
fn fmt_check_exits_74_when_its_diff_cannot_be_written_and_0_when_it_has_none() {
    let scratch = Scratch::new();
    scratch.file("unformatted.papx", UNFORMATTED);
    scratch.file("formatted.papx", VALID);
    let check = |file: &str| pappaya_in(scratch.dir(), &["fmt", "--check", file]);
    let unwritten = run(
        check("unformatted.papx"),
        Access::ReadOnly,
        Access::Writable,
    );
    assert_eq!(
        (unwritten.status, unwritten.stdout.as_str()),
        (Some(74), "")
    );
    assert!(!unwritten.stderr.is_empty());
    let clean = run(check("formatted.papx"), Access::ReadOnly, Access::Writable);
    assert_eq!(clean.seen(), (Some(0), "", ""));
}

#[test]
fn conformance_exits_74_when_its_report_cannot_be_written() {
    let suite = || pappaya_in(&repo_root(), &["conformance", "conformance"]);
    let cases = programs_in("conformance", "expect").len();
    let report = run(suite(), Access::Writable, Access::Writable);
    let wanted = format!("PASS {cases}\nFAIL 0\nUNTESTED: none\nUNTESTED CODES: none\n");
    assert_eq!(report.seen(), (Some(0), wanted.as_str(), ""));
    let unwritten = run(suite(), Access::ReadOnly, Access::Writable);
    assert_eq!(unwritten.seen(), (Some(74), "", ""));
}

#[test]
fn a_usage_error_that_cannot_be_written_exits_74() {
    let scratch = Scratch::new();
    let bad_flag = || pappaya_in(scratch.dir(), &["check", "--no-such-flag"]);
    let written = run(bad_flag(), Access::Writable, Access::Writable);
    assert_eq!(written.status, Some(64));
    assert!(!written.stderr.is_empty());
    let unwritten = run(bad_flag(), Access::Writable, Access::ReadOnly);
    assert_eq!(unwritten.seen(), (Some(74), "", ""));
}

#[test]
fn fmt_check_writes_later_diffs_after_a_diagnostic_it_cannot_write_and_exits_74() {
    let scratch = Scratch::new();
    scratch.file("unparsed.papx", UNPARSED);
    scratch.file("unformatted.papx", UNFORMATTED);
    let unwritten = run(
        pappaya_in(
            scratch.dir(),
            &["fmt", "--check", "unparsed.papx", "unformatted.papx"],
        ),
        Access::Writable,
        Access::ReadOnly,
    );
    assert_eq!(unwritten.status, Some(74));
    assert!(
        unwritten.stdout.contains("unformatted.papx"),
        "{}",
        unwritten.stdout
    );
}

#[cfg(unix)]
#[test]
fn fmt_keeps_74_from_a_listing_report_it_lost_when_a_later_usage_error_is_written() {
    use std::os::fd::{AsFd, AsRawFd};
    use std::os::unix::net::UnixDatagram;
    let scratch = Scratch::new();
    scratch.file("README.md", "");
    let (sender, receiver) = UnixDatagram::pair().expect("a datagram pair");
    let largest: libc::c_int = 2048;
    let size_set = unsafe {
        libc::setsockopt(
            sender.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_SNDBUF,
            (&raw const largest).cast(),
            libc::socklen_t::try_from(size_of::<libc::c_int>()).expect("an option size"),
        )
    };
    assert_eq!(size_set, 0, "{}", std::io::Error::last_os_error());
    let missing = "missing/".repeat(750);
    let finished = bounded::output(bounded::started(
        pappaya_in(scratch.dir(), &["fmt", &missing, "README.md"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(
                sender
                    .as_fd()
                    .try_clone_to_owned()
                    .expect("the sending end"),
            )),
    ));
    receiver
        .set_nonblocking(true)
        .expect("the receiving end stops waiting");
    let mut buffer = vec![0; 65536];
    let delivered = std::iter::from_fn(|| receiver.recv(&mut buffer).ok()).count();
    assert_eq!((finished.status.code(), delivered), (Some(74), 1));
}
