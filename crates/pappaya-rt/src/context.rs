use std::io::{BufRead, Write};
use std::num::NonZeroU32;
use std::process::ExitCode;
use std::thread::JoinHandle;

use crate::abort::{Reason, Site, Source, abort, remember, sentence_site};
use crate::list::List;
use crate::show::Show;
use crate::streams::{standard_error, standard_input, standard_output};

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
    let mut shared = Shared {
        arguments: read_arguments(),
        input: standard_input(),
    };
    main(&mut Cx {
        depth: 0,
        shared: &mut shared,
    })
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
    refusal: &mut dyn Write,
    main: fn(&mut Cx<'_>) -> u8,
) -> ExitCode {
    match launch(PROGRAM_STACK_BYTES, Box::new(move || started(main))) {
        Ok(worker) => worker.join().map_or(ExitCode::FAILURE, ExitCode::from),
        Err(error) => {
            let _ = writeln!(refusal, "{}", refused_launch(source, &error));
            ExitCode::from(EXIT_ABORT)
        }
    }
}

fn refused_launch(source: Source, error: &std::io::Error) -> String {
    let refused = format!(
        "the system refused a thread with the {} MiB stack that {MAX_CALL_DEPTH} nested calls need (R17): {error}; the program did not start",
        PROGRAM_STACK_BYTES >> 20
    );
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
    final_write(standard_output(), &text, at);
}

fn final_write(mut stream: impl Write, text: &str, at: Site) {
    let written = stream
        .write_all(text.as_bytes())
        .and_then(|()| stream.flush());
    if written.is_err() {
        abort(at, Reason::ResultUnwritten);
    }
}

pub fn finish_value<T: Show>(value: &T, at: Site) -> u8 {
    write_unless_unit(value, at);
    EXIT_SUCCESS
}

pub fn finish_result<T: Show, E: Show>(value: &Result<T, E>, at: Site) -> u8 {
    match value {
        Ok(carried) => {
            write_unless_unit(carried, at);
            EXIT_SUCCESS
        }
        Err(error) => {
            let text = format!("error: {}\n", error.error_text());
            final_write(standard_error(), &text, at);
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
