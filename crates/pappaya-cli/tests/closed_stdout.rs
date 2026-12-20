mod command;
mod common;
mod feed;

use std::process::{Command, Stdio};

use common::{Scratch, text};

const CLOSED_STDOUT_TEST: &str = "run_aborts_when_standard_output_is_gone";

fn tests_in_this_binary() -> Vec<String> {
    let out = Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--list", "--format", "terse"])
        .stdin(Stdio::null())
        .output()
        .expect("this test binary lists its tests");
    assert!(out.status.success(), "{out:?}");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.rsplit_once(": "))
        .map(|(name, _)| name.to_string())
        .collect()
}

#[test]
fn run_aborts_when_standard_output_is_gone() {
    assert_eq!(tests_in_this_binary(), [CLOSED_STDOUT_TEST]);
    let scratch = Scratch::new();
    let file = scratch.file(
        "echo.papx",
        "function main(input: Stdin, out: Stdout) -> Result[Unit, IoError] {\n    let text = read_all(input)?;\n    print(out, text);\n    return Ok(());\n}\n",
    );
    let mut child = command::pappaya()
        .arg("run")
        .arg(&file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("pappaya starts");
    drop(child.stdout.take());
    let out = feed::output(child, b"hello");
    assert_eq!(out.status.code(), Some(2));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("R0005 (R18) standard output could not be written"),
        "{stderr}"
    );
}
