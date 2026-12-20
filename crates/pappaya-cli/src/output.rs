use std::io::{self, Write};
use std::process::ExitCode;

use pappaya_interp::{standard_error, standard_output};

pub const EXIT_UNREPORTED: u8 = 74;

pub fn print_stdout(text: &str) -> io::Result<()> {
    write_stdout(&format!("{text}\n"))
}

pub fn print_stderr(text: &str) -> io::Result<()> {
    let mut stderr = standard_error();
    stderr.write_all(format!("{text}\n").as_bytes())?;
    stderr.flush()
}

pub fn write_stdout(text: &str) -> io::Result<()> {
    let mut stdout = standard_output();
    stdout.write_all(text.as_bytes())?;
    stdout.flush()
}

pub fn status_once_written(written: io::Result<()>, status: u8) -> u8 {
    match written {
        Ok(()) => status,
        Err(_) => EXIT_UNREPORTED,
    }
}

pub fn exit_once_written(written: io::Result<()>, status: u8) -> ExitCode {
    ExitCode::from(status_once_written(written, status))
}

pub fn exit_after_stderr(message: &str, status: u8) -> ExitCode {
    exit_once_written(print_stderr(message), status)
}
