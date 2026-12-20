use std::sync::Arc;

use pappaya_diag::Span;
use pappaya_resolved::{ChoiceShape, Handle, IoFailure};

use crate::host::{Host, RenamePath, Stream};
use crate::value::Value;
use crate::{Abort, Reason};

const STANDARD_INPUT: &str = "standard input";

pub(crate) struct IoContext<'c> {
    pub(crate) host: &'c mut dyn Host,
    pub(crate) io_error: &'c Arc<ChoiceShape>,
}

impl IoContext<'_> {
    fn outcome(&self, result: Result<Value, IoFailure>, source: &str) -> Value {
        match result {
            Ok(value) => Value::ok(value),
            Err(failure) => Value::err(Value::Choice {
                shape: self.io_error.clone(),
                option: failure.option(),
                values: vec![Value::Str(source.to_string())],
            }),
        }
    }

    pub(crate) fn read_line(&mut self, input: Handle) -> Value {
        let line = self
            .host
            .read_line(input)
            .map(|line| Value::optional(line.map(Value::Str)));
        self.outcome(line, STANDARD_INPUT)
    }

    pub(crate) fn read_all(&mut self, input: Handle) -> Value {
        let all = self.host.read_all(input).map(Value::Str);
        self.outcome(all, STANDARD_INPUT)
    }

    pub(crate) fn write(&mut self, stream: Stream, text: &str, span: Span) -> Result<Value, Abort> {
        self.host.write(stream, text).map_err(|_| {
            Abort::new(
                span,
                Reason::Unwritten {
                    stream: stream.name(),
                },
            )
        })?;
        Ok(Value::Unit)
    }

    pub(crate) fn read_file(&mut self, fs: Handle, path: &str) -> Value {
        let read = self.host.read_file(fs, path).map(Value::Str);
        self.outcome(read, path)
    }

    pub(crate) fn write_file(&mut self, fs: Handle, path: &str, text: &str) -> Value {
        let written = self.host.write_file(fs, path, text).map(|()| Value::Unit);
        self.outcome(written, path)
    }

    pub(crate) fn rename_file(&mut self, fs: Handle, from: &str, to: &str) -> Value {
        match self.host.rename_file(fs, from, to) {
            Ok(()) => Value::ok(Value::Unit),
            Err((failure, RenamePath::From)) => self.outcome(Err(failure), from),
            Err((failure, RenamePath::To)) => self.outcome(Err(failure), to),
        }
    }
}
