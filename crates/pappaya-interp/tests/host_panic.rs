use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};

use pappaya_check::check;
use pappaya_check::resolved::{Handle, IoFailure, Program};
use pappaya_interp::{
    Host, MemoryHost, RenameFailure, Stream, Undelivered, run_main, run_main_limited,
};
use pappaya_syntax::parse;

const ARGUMENTS_SENTINEL: &str = "host arguments sentinel";
const READ_LINE_SENTINEL: &str = "host read_line sentinel";
const BUDGET: u64 = 1_000_000;

const ASKS_FOR_ARGUMENTS: &str = "function main(args: List[String]) -> Int { return 0; }";
const READS_ONE_LINE: &str =
    "function main(input: Stdin) -> Result[Option[String], IoError] { return read_line(input); }";

enum Fault {
    Arguments,
    ReadLine,
}

struct PanickingHost {
    fault: Fault,
    host: MemoryHost,
}

impl PanickingHost {
    fn new(fault: Fault) -> PanickingHost {
        PanickingHost {
            fault,
            host: MemoryHost {
                arguments: vec!["one".into()],
                input: "a line\n".into(),
                ..MemoryHost::default()
            },
        }
    }
}

impl Host for PanickingHost {
    fn arguments(&self) -> Vec<String> {
        match self.fault {
            Fault::Arguments => panic_any(ARGUMENTS_SENTINEL),
            Fault::ReadLine => self.host.arguments(),
        }
    }

    fn read_line(&mut self, input: Handle) -> Result<Option<String>, IoFailure> {
        match self.fault {
            Fault::ReadLine => panic_any(READ_LINE_SENTINEL),
            Fault::Arguments => self.host.read_line(input),
        }
    }

    fn read_all(&mut self, input: Handle) -> Result<String, IoFailure> {
        self.host.read_all(input)
    }

    fn write(&mut self, stream: Stream, text: &str) -> Result<(), Undelivered> {
        self.host.write(stream, text)
    }

    fn read_file(&mut self, fs: Handle, path: &str) -> Result<String, IoFailure> {
        self.host.read_file(fs, path)
    }

    fn write_file(&mut self, fs: Handle, path: &str, text: &str) -> Result<(), IoFailure> {
        self.host.write_file(fs, path, text)
    }

    fn rename_file(&mut self, fs: Handle, from: &str, to: &str) -> Result<(), RenameFailure> {
        self.host.rename_file(fs, from, to)
    }
}

fn checked(src: &str) -> Program {
    let program = parse(src).expect("test program parses");
    check(&program).unwrap_or_else(|diagnostics| {
        let problems: Vec<_> = diagnostics
            .into_iter()
            .map(|d| (d.code.id(), d.message))
            .collect();
        panic!("test program must pass the checker: {problems:?}")
    })
}

fn assert_propagated<T: std::fmt::Debug>(
    caught: Result<T, Box<dyn Any + Send>>,
    sentinel: &'static str,
) {
    match caught {
        Err(payload) => match payload.downcast::<&'static str>() {
            Ok(message) => assert_eq!(*message, sentinel),
            Err(_) => panic!("the panic payload is not the host's sentinel `{sentinel}`"),
        },
        Ok(outcome) => panic!("the host panic `{sentinel}` was turned into {outcome:?}"),
    }
}

fn through_run_main(src: &str, fault: Fault) -> Result<impl std::fmt::Debug, Box<dyn Any + Send>> {
    let program = checked(src);
    let mut host = PanickingHost::new(fault);
    catch_unwind(AssertUnwindSafe(|| run_main(&program, &mut host)))
}

fn through_run_main_limited(
    src: &str,
    fault: Fault,
) -> Result<impl std::fmt::Debug, Box<dyn Any + Send>> {
    let program = checked(src);
    let mut host = PanickingHost::new(fault);
    catch_unwind(AssertUnwindSafe(|| {
        run_main_limited(&program, &mut host, BUDGET)
    }))
}

#[test]
fn a_panic_in_arguments_propagates_out_of_run_main() {
    assert_propagated(
        through_run_main(ASKS_FOR_ARGUMENTS, Fault::Arguments),
        ARGUMENTS_SENTINEL,
    );
}

#[test]
fn a_panic_in_arguments_propagates_out_of_run_main_limited() {
    assert_propagated(
        through_run_main_limited(ASKS_FOR_ARGUMENTS, Fault::Arguments),
        ARGUMENTS_SENTINEL,
    );
}

#[test]
fn a_panic_in_read_line_propagates_out_of_run_main() {
    assert_propagated(
        through_run_main(READS_ONE_LINE, Fault::ReadLine),
        READ_LINE_SENTINEL,
    );
}

#[test]
fn a_panic_in_read_line_propagates_out_of_run_main_limited() {
    assert_propagated(
        through_run_main_limited(READS_ONE_LINE, Fault::ReadLine),
        READ_LINE_SENTINEL,
    );
}
