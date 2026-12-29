use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use pappaya_check::resolved::{Handle, IoFailure};
use pappaya_diag::rules::CORE;
use pappaya_diag::{Diagnostic, Span, escaped_where_unseen};
use pappaya_interp::{Host, RenameFailure, Stream, Undelivered, standard_error};
use serde::Serialize;

use crate::output::{exit_after_stderr, status_once_written};

pub const VERSION: u8 = 1;
const SEVERITY: &str = "error";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Text,
    Json,
}

static JSON_CHOSEN: AtomicBool = AtomicBool::new(false);
static OBJECTS_WRITTEN: AtomicUsize = AtomicUsize::new(0);

pub fn choose(form: Form) {
    JSON_CHOSEN.store(form == Form::Json, Ordering::SeqCst);
}

pub fn chosen() -> Form {
    if JSON_CHOSEN.load(Ordering::SeqCst) {
        Form::Json
    } else {
        Form::Text
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Parse,
    Check,
    English,
    Run,
    Build,
    Toolchain,
    Usage,
    Internal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Position {
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}

impl Range {
    pub fn between(start: (u32, u32), end: (u32, u32)) -> Range {
        Range {
            start: Position {
                line: start.0,
                column: start.1,
            },
            end: Position {
                line: end.0,
                column: end.1,
            },
        }
    }

    pub fn of(span: Span) -> Range {
        Range::between((span.line, span.col), (span.end_line, span.end_col))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Edit {
    range: Range,
    replacement: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Fix {
    message: String,
    edits: Vec<Edit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Object {
    version: u8,
    stage: Stage,
    severity: &'static str,
    message: String,
    code: Option<&'static str>,
    rule: Option<String>,
    file: Option<String>,
    range: Option<Range>,
    chapter: Option<String>,
    sentence: Option<usize>,
    fix: Option<Fix>,
}

impl Object {
    pub fn new(stage: Stage, message: impl Into<String>) -> Object {
        Object {
            version: VERSION,
            stage,
            severity: SEVERITY,
            message: message.into(),
            code: None,
            rule: None,
            file: None,
            range: None,
            chapter: None,
            sentence: None,
            fix: None,
        }
    }

    pub fn strict(stage: Stage, file: &str, diagnostic: &Diagnostic) -> Object {
        let fix = diagnostic.fix.as_ref().map(|fix| Fix {
            message: fix.message.clone(),
            edits: fix
                .edits
                .iter()
                .map(|edit| Edit {
                    range: Range::of(edit.span),
                    replacement: edit.replacement.clone(),
                })
                .collect(),
        });
        Object {
            fix,
            ..Object::new(stage, diagnostic.message.as_str())
                .coded(diagnostic.code.id(), CORE, diagnostic.rule())
                .in_file(file)
                .at(Range::of(diagnostic.span))
        }
    }

    pub fn coded(self, code: &'static str, chapter: &str, rule: &str) -> Object {
        Object {
            code: Some(code),
            rule: Some(format!("{chapter}:{rule}")),
            ..self
        }
    }

    pub fn in_file(self, file: impl Into<String>) -> Object {
        Object {
            file: Some(file.into()),
            ..self
        }
    }

    pub fn at(self, range: Range) -> Object {
        Object {
            range: Some(range),
            ..self
        }
    }

    pub fn in_chapter(self, chapter: Option<String>) -> Object {
        Object { chapter, ..self }
    }

    pub fn fixed_by(self, sentence: &str, range: Range) -> Object {
        Object {
            fix: Some(Fix {
                message: sentence.to_string(),
                edits: vec![Edit {
                    range,
                    replacement: sentence.to_string(),
                }],
            }),
            ..self
        }
    }

    pub fn in_sentence(self, sentence: usize) -> Object {
        Object {
            sentence: Some(sentence),
            ..self
        }
    }
}

#[derive(Serialize)]
struct Output<'t> {
    version: u8,
    output: &'t str,
}

#[derive(Serialize)]
struct End {
    version: u8,
    end: bool,
    count: usize,
    stopped: bool,
}

pub fn line_of(record: &impl Serialize) -> String {
    let json = serde_json::to_string(record).expect("a record of the format serialises");
    format!("{}\n", escaped_where_unseen(&json))
}

fn written(out: &mut dyn Write, line: &str) -> io::Result<()> {
    out.write_all(line.as_bytes())?;
    out.flush()
}

pub fn write_object(out: &mut dyn Write, object: &Object) -> io::Result<()> {
    OBJECTS_WRITTEN.fetch_add(1, Ordering::SeqCst);
    written(out, &line_of(object))
}

pub fn write_end(out: &mut dyn Write) -> io::Result<()> {
    write_end_stopped(out, false)
}

fn write_end_stopped(out: &mut dyn Write, stopped: bool) -> io::Result<()> {
    let end = End {
        version: VERSION,
        end: true,
        count: OBJECTS_WRITTEN.load(Ordering::SeqCst),
        stopped,
    };
    written(out, &line_of(&end))
}

pub fn write_output(out: &mut dyn Write, text: &str) -> io::Result<()> {
    written(
        out,
        &line_of(&Output {
            version: VERSION,
            output: text,
        }),
    )
}

pub fn write_all(out: &mut dyn Write, objects: impl IntoIterator<Item = Object>) -> io::Result<()> {
    write_all_stopped(out, objects, false)
}

pub fn write_all_stopped(
    out: &mut dyn Write,
    objects: impl IntoIterator<Item = Object>,
    stopped: bool,
) -> io::Result<()> {
    for object in objects {
        write_object(out, &object)?;
    }
    write_end_stopped(out, stopped)
}

pub fn reported(objects: impl IntoIterator<Item = Object>, status: u8) -> ExitCode {
    reported_stopped(objects, false, status)
}

pub fn reported_stopped(
    objects: impl IntoIterator<Item = Object>,
    stopped: bool,
    status: u8,
) -> ExitCode {
    ExitCode::from(status_once_written(
        write_all_stopped(&mut standard_error(), objects, stopped),
        status,
    ))
}

pub fn stopped(form: Form, said: &str, object: Object, status: u8) -> ExitCode {
    match form {
        Form::Text => exit_after_stderr(said, status),
        Form::Json => reported([object], status),
    }
}

pub fn named(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub struct Recorded<'h> {
    host: &'h mut dyn Host,
    errors: &'h mut dyn Write,
}

impl<'h> Recorded<'h> {
    pub fn new(host: &'h mut dyn Host, errors: &'h mut dyn Write) -> Recorded<'h> {
        Recorded { host, errors }
    }
}

impl Host for Recorded<'_> {
    fn arguments(&self) -> Vec<String> {
        self.host.arguments()
    }

    fn read_line(&mut self, input: Handle) -> Result<Option<String>, IoFailure> {
        self.host.read_line(input)
    }

    fn read_all(&mut self, input: Handle) -> Result<String, IoFailure> {
        self.host.read_all(input)
    }

    fn write(&mut self, stream: Stream, text: &str) -> Result<(), Undelivered> {
        match stream {
            Stream::Stdout => self.host.write(stream, text),
            Stream::Stderr => write_output(self.errors, text).map_err(|_| Undelivered),
        }
    }

    fn write_stdout(&mut self, text: &str, at: Span) -> Result<(), Span> {
        self.host.write_stdout(text, at)
    }

    fn deliver_stdout(&mut self) -> Result<(), Span> {
        self.host.deliver_stdout()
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
