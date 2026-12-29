use std::sync::Arc;

use pappaya_diag::Span;
use pappaya_resolved::{ChoiceShape, Handle, IoFailure};

use crate::host::{Host, RenamePath, Stream};
use crate::value::Value;
use crate::{Abort, Reason};

const STANDARD_INPUT: &str = "standard input";

fn unwritten(at: Span, stream: Stream) -> Abort {
    Abort::new(
        at,
        Reason::Unwritten {
            stream: stream.name(),
        },
    )
}

pub(crate) fn deliver_stdout(host: &mut dyn Host) -> Result<(), Abort> {
    host.deliver_stdout()
        .map_err(|at| unwritten(at, Stream::Stdout))
}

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

    pub(crate) fn read_line(&mut self, input: Handle) -> Result<Value, Abort> {
        deliver_stdout(self.host)?;
        let line = self
            .host
            .read_line(input)
            .map(|line| Value::optional(line.map(Value::Str)));
        Ok(self.outcome(line, STANDARD_INPUT))
    }

    pub(crate) fn read_all(&mut self, input: Handle) -> Result<Value, Abort> {
        deliver_stdout(self.host)?;
        let all = self.host.read_all(input).map(Value::Str);
        Ok(self.outcome(all, STANDARD_INPUT))
    }

    pub(crate) fn write(&mut self, stream: Stream, text: &str, span: Span) -> Result<Value, Abort> {
        match stream {
            Stream::Stdout => self
                .host
                .write_stdout(text, span)
                .map_err(|at| unwritten(at, stream))?,
            Stream::Stderr => {
                deliver_stdout(self.host)?;
                self.host
                    .write(stream, text)
                    .map_err(|_| unwritten(span, stream))?;
            }
        }
        Ok(Value::Unit)
    }

    pub(crate) fn read_file(&mut self, fs: Handle, path: &str) -> Result<Value, Abort> {
        deliver_stdout(self.host)?;
        let read = self.host.read_file(fs, path).map(Value::Str);
        Ok(self.outcome(read, path))
    }

    pub(crate) fn write_file(
        &mut self,
        fs: Handle,
        path: &str,
        text: &str,
    ) -> Result<Value, Abort> {
        deliver_stdout(self.host)?;
        let written = self.host.write_file(fs, path, text).map(|()| Value::Unit);
        Ok(self.outcome(written, path))
    }

    pub(crate) fn rename_file(&mut self, fs: Handle, from: &str, to: &str) -> Result<Value, Abort> {
        deliver_stdout(self.host)?;
        Ok(match self.host.rename_file(fs, from, to) {
            Ok(()) => Value::ok(Value::Unit),
            Err((failure, RenamePath::From)) => self.outcome(Err(failure), from),
            Err((failure, RenamePath::To)) => self.outcome(Err(failure), to),
        })
    }
}
