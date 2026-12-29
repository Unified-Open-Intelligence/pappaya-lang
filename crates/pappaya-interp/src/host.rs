use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use pappaya_diag::Span;
use pappaya_resolved::{Handle, IoFailure};
use pappaya_rt::{MoveFailure, PendingOutput, stdout_is_immediate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Stdout,
    Stderr,
}

impl Stream {
    pub fn name(self) -> &'static str {
        match self {
            Stream::Stdout => "standard output",
            Stream::Stderr => "standard error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Undelivered;

pub use pappaya_rt::RenamePath;

pub type RenameFailure = (IoFailure, RenamePath);

pub trait Host {
    fn arguments(&self) -> Vec<String>;
    fn read_line(&mut self, input: Handle) -> Result<Option<String>, IoFailure>;
    fn read_all(&mut self, input: Handle) -> Result<String, IoFailure>;
    fn write(&mut self, stream: Stream, text: &str) -> Result<(), Undelivered>;
    fn write_stdout(&mut self, text: &str, at: Span) -> Result<(), Span> {
        self.write(Stream::Stdout, text).map_err(|_| at)
    }
    fn deliver_stdout(&mut self) -> Result<(), Span> {
        Ok(())
    }
    fn read_file(&mut self, fs: Handle, path: &str) -> Result<String, IoFailure>;
    fn write_file(&mut self, fs: Handle, path: &str, text: &str) -> Result<(), IoFailure>;
    fn rename_file(&mut self, fs: Handle, from: &str, to: &str) -> Result<(), RenameFailure>;
}

fn without_line_ending(line: &str) -> &str {
    line.strip_suffix("\r\n")
        .or_else(|| line.strip_suffix('\n'))
        .unwrap_or(line)
}

fn failure(error: &io::Error) -> IoFailure {
    match error.kind() {
        io::ErrorKind::NotFound => IoFailure::NotFound,
        io::ErrorKind::PermissionDenied => IoFailure::Denied,
        _ => IoFailure::Failed,
    }
}

fn text(bytes: Vec<u8>) -> Result<String, IoFailure> {
    String::from_utf8(bytes).map_err(|_| IoFailure::NotText)
}

type Input = Box<dyn BufRead>;
type Output = Box<dyn Write>;

#[cfg(unix)]
mod descriptors {
    use std::ffi::{c_int, c_void};
    use std::io::{self, Read, Write};
    use std::os::fd::{AsRawFd, BorrowedFd, RawFd};

    unsafe extern "C" {
        fn read(fd: c_int, buffer: *mut c_void, count: usize) -> isize;
        fn write(fd: c_int, buffer: *const c_void, count: usize) -> isize;
    }

    const MOST_AT_ONCE: usize = c_int::MAX as usize - 1;

    pub struct Descriptor(BorrowedFd<'static>);

    impl Descriptor {
        pub fn standard(fd: RawFd) -> Descriptor {
            Descriptor(unsafe { BorrowedFd::borrow_raw(fd) })
        }
    }

    fn moved(call: impl Fn() -> isize) -> io::Result<usize> {
        loop {
            if let Ok(count) = usize::try_from(call()) {
                return Ok(count);
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }

    impl Read for Descriptor {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let count = buffer.len().min(MOST_AT_ONCE);
            let fd = self.0.as_raw_fd();
            let at = buffer.as_mut_ptr().cast();
            moved(|| unsafe { read(fd, at, count) })
        }
    }

    impl Write for Descriptor {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let count = bytes.len().min(MOST_AT_ONCE);
            let fd = self.0.as_raw_fd();
            let at = bytes.as_ptr().cast();
            moved(|| unsafe { write(fd, at, count) })
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
}

#[cfg(unix)]
use descriptors::Descriptor;

#[cfg(unix)]
pub fn standard_input() -> impl io::Read {
    Descriptor::standard(0)
}

#[cfg(unix)]
pub fn standard_output() -> impl Write {
    Descriptor::standard(1)
}

#[cfg(unix)]
pub fn standard_error() -> impl Write {
    Descriptor::standard(2)
}

#[cfg(not(unix))]
pub fn standard_input() -> impl io::Read {
    io::stdin()
}

#[cfg(not(unix))]
pub fn standard_output() -> impl Write {
    io::stdout()
}

#[cfg(not(unix))]
pub fn standard_error() -> impl Write {
    io::stderr()
}

fn standard_streams() -> (Input, Output, Output) {
    (
        Box::new(io::BufReader::new(standard_input())),
        Box::new(standard_output()),
        Box::new(standard_error()),
    )
}

fn read_from_disk(path: &Path) -> Result<String, IoFailure> {
    text(fs::read(path).map_err(|error| failure(&error))?)
}

fn write_to_disk(path: &Path, text: &str) -> Result<(), IoFailure> {
    fs::write(path, text).map_err(|error| failure(&error))
}

fn rename_on_disk(from: &Path, to: &Path) -> Result<(), RenameFailure> {
    pappaya_rt::move_file(from, to).map_err(|(failure, path)| {
        let failure = match failure {
            MoveFailure::NotFound => IoFailure::NotFound,
            MoveFailure::Denied => IoFailure::Denied,
            MoveFailure::Failed => IoFailure::Failed,
        };
        (failure, path)
    })
}

pub struct SystemHost {
    arguments: Vec<String>,
    stdin: Input,
    stdout: Output,
    pending: PendingOutput<Span>,
    stderr: Output,
    folder: Option<PathBuf>,
}

impl SystemHost {
    pub fn new(arguments: Vec<String>) -> SystemHost {
        let (stdin, stdout, stderr) = standard_streams();
        SystemHost {
            arguments,
            stdin,
            stdout,
            pending: PendingOutput::new(stdout_is_immediate()),
            stderr,
            folder: None,
        }
    }

    pub fn with_streams(
        arguments: Vec<String>,
        stdin: impl BufRead + 'static,
        stdout: impl Write + 'static,
        stderr: impl Write + 'static,
    ) -> SystemHost {
        SystemHost {
            arguments,
            stdin: Box::new(stdin),
            stdout: Box::new(stdout),
            pending: PendingOutput::new(true),
            stderr: Box::new(stderr),
            folder: None,
        }
    }

    pub fn working_in(self, folder: PathBuf) -> SystemHost {
        SystemHost {
            folder: Some(folder),
            ..self
        }
    }

    fn on_disk(&self, path: &str) -> PathBuf {
        match &self.folder {
            Some(folder) if !path.is_empty() => folder.join(path),
            _ => PathBuf::from(path),
        }
    }
}

impl Host for SystemHost {
    fn arguments(&self) -> Vec<String> {
        self.arguments.clone()
    }

    fn read_line(&mut self, _input: Handle) -> Result<Option<String>, IoFailure> {
        let mut bytes = Vec::new();
        self.stdin
            .read_until(b'\n', &mut bytes)
            .map_err(|error| failure(&error))?;
        if bytes.is_empty() {
            return Ok(None);
        }
        let line = text(bytes)?;
        Ok(Some(without_line_ending(&line).to_string()))
    }

    fn read_all(&mut self, _input: Handle) -> Result<String, IoFailure> {
        let mut bytes = Vec::new();
        self.stdin
            .read_to_end(&mut bytes)
            .map_err(|error| failure(&error))?;
        text(bytes)
    }

    fn write(&mut self, stream: Stream, text: &str) -> Result<(), Undelivered> {
        let output = match stream {
            Stream::Stdout => &mut self.stdout,
            Stream::Stderr => &mut self.stderr,
        };
        output
            .write_all(text.as_bytes())
            .and_then(|()| output.flush())
            .map_err(|_| Undelivered)
    }

    fn write_stdout(&mut self, text: &str, at: Span) -> Result<(), Span> {
        self.pending.send(&mut self.stdout, text, false, at)
    }

    fn deliver_stdout(&mut self) -> Result<(), Span> {
        self.pending.deliver(&mut self.stdout)
    }

    fn read_file(&mut self, _fs: Handle, path: &str) -> Result<String, IoFailure> {
        read_from_disk(&self.on_disk(path))
    }

    fn write_file(&mut self, _fs: Handle, path: &str, text: &str) -> Result<(), IoFailure> {
        write_to_disk(&self.on_disk(path), text)
    }

    fn rename_file(&mut self, _fs: Handle, from: &str, to: &str) -> Result<(), RenameFailure> {
        rename_on_disk(&self.on_disk(from), &self.on_disk(to))
    }
}

#[derive(Debug, Clone, Default)]
pub struct MemoryHost {
    pub arguments: Vec<String>,
    pub input: String,
    pub stdout: String,
    pub stderr: String,
    pub closed: Option<Stream>,
}

impl Host for MemoryHost {
    fn arguments(&self) -> Vec<String> {
        self.arguments.clone()
    }

    fn read_line(&mut self, _input: Handle) -> Result<Option<String>, IoFailure> {
        if self.input.is_empty() {
            return Ok(None);
        }
        let end = self.input.find('\n').map_or(self.input.len(), |at| at + 1);
        let line: String = self.input.drain(..end).collect();
        Ok(Some(without_line_ending(&line).to_string()))
    }

    fn read_all(&mut self, _input: Handle) -> Result<String, IoFailure> {
        Ok(std::mem::take(&mut self.input))
    }

    fn write(&mut self, stream: Stream, text: &str) -> Result<(), Undelivered> {
        if self.closed == Some(stream) {
            return Err(Undelivered);
        }
        match stream {
            Stream::Stdout => self.stdout.push_str(text),
            Stream::Stderr => self.stderr.push_str(text),
        }
        Ok(())
    }

    fn read_file(&mut self, _fs: Handle, _path: &str) -> Result<String, IoFailure> {
        Err(IoFailure::Denied)
    }

    fn write_file(&mut self, _fs: Handle, _path: &str, _text: &str) -> Result<(), IoFailure> {
        Err(IoFailure::Denied)
    }

    fn rename_file(&mut self, _fs: Handle, _from: &str, _to: &str) -> Result<(), RenameFailure> {
        Err((IoFailure::Denied, RenamePath::From))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use pappaya_check::check;
    use pappaya_syntax::parse;

    use super::*;
    use crate::{Stopped, run_main_limited};

    struct Capture(Rc<RefCell<Vec<u8>>>);

    impl io::Write for Capture {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.borrow_mut().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn held_output_is_delivered_when_the_step_budget_runs_out() {
        let source = r#"function main(out: Stdout) { print(out, "ready"); while true {} }"#;
        let program = check(&parse(source).expect("parses")).expect("checks");
        let captured = Rc::new(RefCell::new(Vec::new()));
        let mut host =
            SystemHost::with_streams(vec![], io::empty(), Capture(captured.clone()), io::sink());
        host.pending = PendingOutput::new(false);
        assert_eq!(
            run_main_limited(&program, &mut host, 40),
            Err(Stopped::OutOfSteps)
        );
        assert_eq!(*captured.borrow(), b"ready\n");
    }
}
