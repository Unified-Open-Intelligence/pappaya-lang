#![cfg(unix)]

mod bounded;
mod command;
mod common;
mod diagnostic_stream;
mod only_test;
mod refused_programs;

use std::process::Stdio;

use common::Scratch;
use diagnostic_stream::{PRINTS_THEN_ABORTS, with_flag, with_stderr};
use pappaya_cli::output::EXIT_UNREPORTED;
use pappaya_interp::EXIT_ABORT;
use refused_programs::{ENGLISH_TWICE, STRICT_PROGRAM};

fn closed_pipe() -> Stdio {
    let (reader, writer) = std::io::pipe().expect("a pipe");
    drop(reader);
    Stdio::from(writer)
}

#[test]
fn a_pipe_whose_reader_has_gone_is_74_unless_the_program_ran() {
    only_test::require("a_pipe_whose_reader_has_gone_is_74_unless_the_program_ran");
    let scratch = Scratch::new();
    scratch.file("program.papx", STRICT_PROGRAM);
    scratch.file("main.pap", ENGLISH_TWICE);
    scratch.file("prints.papx", PRINTS_THEN_ABORTS);
    for file in ["program.papx", "main.pap"] {
        assert_eq!(
            with_stderr(scratch.dir(), &with_flag("check", &[file]), closed_pipe()),
            (Some(EXIT_UNREPORTED), String::new()),
            "{file}"
        );
    }
    assert_eq!(
        with_stderr(
            scratch.dir(),
            &with_flag("run", &["prints.papx"]),
            closed_pipe()
        ),
        (Some(EXIT_ABORT), "a\n".to_string())
    );
}
