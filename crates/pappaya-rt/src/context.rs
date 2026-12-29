use std::io::{BufRead, Write};
use std::num::NonZeroU32;
use std::process::ExitCode;
use std::thread::JoinHandle;

use crate::abort::{Reason, Site, Source, abort, remember, sentence_site};
use crate::diagnostics;
use crate::io::{Output, Stderr, Stdout, deliver_or_abort};
use crate::list::List;
use crate::show::Show;
use crate::streams::{DeliverOnPanic, standard_error, standard_input};

pub const MAX_CALL_DEPTH: usize = 10_000;
pub const EXIT_SUCCESS: u8 = 0;
pub const EXIT_ERR: u8 = 1;
pub const EXIT_ABORT: u8 = 2;

const PROGRAM_STACK_BYTES: usize = 1 << 30;

struct Shared {
    arguments: List<String>,
    input: Box<dyn BufRead>,
}

pub struct Cx<'a> {
    depth: usize,
    shared: &'a mut Shared,
}

impl Cx<'_> {
    pub fn arguments(&self) -> List<String> {
        self.shared.arguments.clone()
    }

    pub(crate) fn input(&mut self) -> &mut dyn BufRead {
        &mut *self.shared.input
    }

    #[inline]
    pub fn entered(&mut self, at: Site) -> Cx<'_> {
        self.check_depth(at);
        Cx {
            depth: self.depth + 1,
            shared: self.shared,
        }
    }

    #[inline]
    pub fn check_depth(&self, at: Site) {
        if self.depth >= MAX_CALL_DEPTH {
            too_deep(at);
        }
    }
}

#[inline]
fn too_deep(at: Site) -> ! {
    too_deep_at([at.line, at.col, at.end_line, at.end_col], at.written_by)
}

#[cold]
#[inline(never)]
fn too_deep_at(span: [u32; 4], written_by: Option<NonZeroU32>) -> ! {
    let [line, col, end_line, end_col] = span;
    abort(
        sentence_site(line, col, end_line, end_col, written_by),
        Reason::CallsTooDeep,
    )
}

fn started(main: fn(&mut Cx<'_>) -> u8) -> u8 {
    let _deliver = DeliverOnPanic;
    let mut shared = Shared {
        arguments: read_arguments(),
        input: standard_input(),
    };
    let result = main(&mut Cx {
        depth: 0,
        shared: &mut shared,
    });
    deliver_or_abort();
    result
}

fn read_arguments() -> List<String> {
    std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect()
}

pub type Program = Box<dyn FnOnce() -> u8 + Send>;

pub type Launch = fn(usize, Program) -> std::io::Result<JoinHandle<u8>>;

pub fn launch_thread(stack_bytes: usize, program: Program) -> std::io::Result<JoinHandle<u8>> {
    std::thread::Builder::new()
        .stack_size(stack_bytes)
        .spawn(program)
}

pub fn run_with(
    launch: Launch,
    source: Source,
    errors: &mut dyn Write,
    main: fn(&mut Cx<'_>) -> u8,
) -> ExitCode {
    let json = diagnostics::select();
    let previous = json.then(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        previous
    });
    let outcome =
        launch(PROGRAM_STACK_BYTES, Box::new(move || started(main))).map(JoinHandle::join);
    if let Some(previous) = previous {
        std::panic::set_hook(previous);
    }
    match outcome {
        Ok(Ok(status)) if json => ExitCode::from(diagnostics::completed(errors, status)),
        Ok(Err(_)) if json => ExitCode::from(diagnostics::panicked(errors)),
        Ok(result) => result.map_or(ExitCode::FAILURE, ExitCode::from),
        Err(error) if json => ExitCode::from(diagnostics::refused(errors, launch_error(&error))),
        Err(error) => {
            let _ = writeln!(errors, "{}", refused_launch(source, &error));
            ExitCode::from(EXIT_ABORT)
        }
    }
}

fn launch_error(error: &std::io::Error) -> String {
    format!(
        "the system refused a thread with the {} MiB stack that {MAX_CALL_DEPTH} nested calls need (R17): {error}; the program did not start",
        PROGRAM_STACK_BYTES >> 20
    )
}

fn refused_launch(source: Source, error: &std::io::Error) -> String {
    let refused = launch_error(error);
    match source.sentences {
        Some(_) => format!(
            "pappaya: {}: {refused}; there is no sentence to point at",
            source.path
        ),
        None => format!("error: {refused}"),
    }
}

pub fn run(source: Source, main: fn(&mut Cx<'_>) -> u8) -> ExitCode {
    remember(source);
    run_with(launch_thread, source, &mut standard_error(), main)
}

fn write_unless_unit<T: Show>(value: &T, at: Site) {
    if value.is_unit() {
        return;
    }
    let mut text = String::new();
    value.show(&mut text);
    text.push('\n');
    final_write(Stdout, &text, at);
}

fn final_write(stream: impl Output, text: &str, at: Site) {
    if stream.send(text).is_err() {
        abort(at, Reason::ResultUnwritten);
    }
}

pub fn finish_value<T: Show>(value: &T, at: Site) -> u8 {
    deliver_or_abort();
    write_unless_unit(value, at);
    EXIT_SUCCESS
}

pub fn finish_result<T: Show, E: Show>(value: &Result<T, E>, at: Site) -> u8 {
    deliver_or_abort();
    match value {
        Ok(carried) => {
            write_unless_unit(carried, at);
            EXIT_SUCCESS
        }
        Err(error) => {
            let text = format!("error: {}\n", error.error_text());
            final_write(Stderr, &text, at);
            EXIT_ERR
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Never {}

impl Show for Never {
    fn show(&self, _: &mut String) {
        match *self {}
    }
}

pub fn never(value: Never) -> ! {
    match value {}
}
