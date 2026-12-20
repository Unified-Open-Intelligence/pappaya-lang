use std::backtrace::Backtrace;
use std::io;

use pappaya_interp::standard_error;

use crate::diagnostics::{self, Form, Object, Stage};
use crate::output::{print_stderr, status_once_written};

pub const EXIT_INTERNAL_ERROR: u8 = 70;

const REPORT: &str = concat!(
    "pappaya ",
    env!("CARGO_PKG_VERSION"),
    ": internal error, please report it at ",
    "https://pappaya.org/about"
);

pub fn install() {
    std::panic::set_hook(Box::new(|_| {
        let status = status_once_written(report(), EXIT_INTERNAL_ERROR);
        std::process::exit(i32::from(status));
    }));
}

fn report() -> io::Result<()> {
    let backtrace = backtrace_wanted().then(|| Backtrace::force_capture().to_string());
    if diagnostics::chosen() == Form::Json {
        let message = match &backtrace {
            Some(backtrace) => format!("{REPORT}\n{backtrace}"),
            None => REPORT.to_string(),
        };
        return diagnostics::write_all(
            &mut standard_error(),
            [Object::new(Stage::Internal, message)],
        );
    }
    print_stderr(REPORT)?;
    if let Some(backtrace) = backtrace {
        print_stderr(&backtrace)?;
    }
    Ok(())
}

fn backtrace_wanted() -> bool {
    std::env::var_os("RUST_BACKTRACE").is_some_and(|setting| setting != "0")
}
