mod builtins;
mod eval;
mod host;
mod io;
mod value;

use pappaya_diag::{Code, Diagnostic, Span, diag};
use pappaya_resolved::Program;
pub use pappaya_rt::{Operation, Reason};

use crate::eval::{Limited, OutOfSteps, Stop, Unlimited};

pub use crate::host::{
    Host, MemoryHost, RenameFailure, RenamePath, Stream, SystemHost, Undelivered, standard_error,
    standard_input, standard_output,
};
pub use crate::value::Value;

pub const MAX_CALL_DEPTH: usize = 10_000;
pub const EXIT_SUCCESS: u8 = 0;
pub const EXIT_ERR: u8 = 1;
pub const EXIT_ABORT: u8 = 2;

#[derive(Debug, Clone, PartialEq)]
pub struct Abort {
    pub code: Code,
    pub reason: Reason,
    pub span: Span,
}

impl Abort {
    pub(crate) fn new(span: Span, reason: Reason) -> Abort {
        Abort {
            code: code_of(reason),
            reason,
            span,
        }
    }

    pub fn message(&self) -> String {
        self.reason.in_strict_code()
    }

    pub fn to_diagnostic(&self) -> Diagnostic {
        diag(self.code, self.span, self.message())
    }
}

fn code_of(reason: Reason) -> Code {
    match reason {
        Reason::Overflow { .. } | Reason::NegativeOverflow | Reason::AbsoluteOverflow => {
            Code::IntegerOverflow
        }
        Reason::NoItem { .. } | Reason::NoPart { .. } => Code::IndexOutOfRange,
        Reason::DivisionByZero => Code::DivisionByZero,
        Reason::CallsTooDeep => Code::CallTooDeep,
        Reason::Unwritten { .. } | Reason::ResultUnwritten => Code::OutputFailed,
    }
}

pub const BYTES_PER_STEP: usize = 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum Halt {
    Abort(Abort),
    Malformed(String),
}

impl From<Abort> for Halt {
    fn from(abort: Abort) -> Self {
        Halt::Abort(abort)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stopped {
    Halt(Halt),
    OutOfSteps,
}

pub fn run_main(program: &Program, host: &mut dyn Host) -> Result<Value, Halt> {
    eval::Interpreter::new(program, host, Unlimited)
        .run_main()
        .map_err(|stop| match stop {
            Stop::Halt(halt) => halt,
            Stop::Spent(never) => match never {},
        })
}

pub fn run_main_limited(
    program: &Program,
    host: &mut dyn Host,
    steps: u64,
) -> Result<Value, Stopped> {
    eval::Interpreter::new(program, host, Limited(steps))
        .run_main()
        .map_err(|stop| match stop {
            Stop::Halt(halt) => Stopped::Halt(halt),
            Stop::Spent(OutOfSteps) => Stopped::OutOfSteps,
        })
}

pub fn run_program(program: &Program, host: &mut dyn Host) -> Result<u8, Halt> {
    let value = run_main(program, host)?;
    finish(&value, host).map_err(|Undelivered| {
        let entry = program.function(program.main()).span;
        Abort::new(
            Span {
                sentence: None,
                ..entry
            },
            Reason::ResultUnwritten,
        )
        .into()
    })
}

fn finish(value: &Value, host: &mut dyn Host) -> Result<u8, Undelivered> {
    let status = match value {
        Value::Result(Err(error)) => {
            let message = match error.as_ref() {
                Value::Str(text) => text.clone(),
                other => other.to_string(),
            };
            host.write(Stream::Stderr, &format!("error: {message}\n"))?;
            EXIT_ERR
        }
        Value::Result(Ok(carried)) => {
            write_unless_unit(carried, host)?;
            EXIT_SUCCESS
        }
        other => {
            write_unless_unit(other, host)?;
            EXIT_SUCCESS
        }
    };
    Ok(status)
}

fn write_unless_unit(value: &Value, host: &mut dyn Host) -> Result<(), Undelivered> {
    if matches!(value, Value::Unit) {
        return Ok(());
    }
    host.write(Stream::Stdout, &format!("{value}\n"))
}
