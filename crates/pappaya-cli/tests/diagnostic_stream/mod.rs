use std::fs::{self, File};
use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::common::Scratch;
use crate::{bounded, command};

const FLAG: [&str; 2] = ["--diagnostics", "json"];
pub const PRINTS_THEN_ABORTS: &str = "function main(out: Stdout, err: Stderr) {\n    print(out, \"a\");\n    print(err, \"noted\");\n    let zero = 0;\n    print(out, to_string(1 / zero));\n}\n";

pub fn pappaya_in(folder: &Path, args: &[&str]) -> Command {
    let mut pappaya = command::pappaya();
    pappaya
        .current_dir(folder)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    pappaya
}

pub fn with_flag<'a>(command: &'a str, rest: &[&'a str]) -> Vec<&'a str> {
    [&[command][..], &FLAG, rest].concat()
}

pub fn status(output: &Output) -> Option<u8> {
    output
        .status
        .code()
        .and_then(|code| u8::try_from(code).ok())
}

pub fn with_stderr(folder: &Path, args: &[&str], stderr: Stdio) -> (Option<u8>, String) {
    let streams = Scratch::new();
    let stdout_file = streams.dir().join("stdout.txt");
    let mut command = pappaya_in(folder, args);
    command
        .stdout(File::create(&stdout_file).expect("a file for standard output"))
        .stderr(stderr);
    let finished = bounded::output(bounded::started(&mut command));
    let stdout = fs::read_to_string(&stdout_file).expect("standard output");
    (status(&finished), stdout)
}
