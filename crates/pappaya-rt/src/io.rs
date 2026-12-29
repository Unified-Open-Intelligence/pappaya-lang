use std::fs;
use std::io::{self, Write};
use std::path::Path;

use crate::abort::{Reason, Site, abort};
use crate::context::Cx;
use crate::diagnostics;
use crate::show::Show;
use crate::streams::{deliver_stdout, hold_stdout, standard_error, standard_output};

const STANDARD_INPUT: &str = "standard input";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stdin;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stdout;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stderr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fs;

pub trait Output: Copy {
    fn name(self) -> &'static str;
    fn send(self, text: &str) -> io::Result<()>;

    fn send_at(self, text: &str, line: bool, at: Site) {
        deliver_or_abort();
        let sent = if line {
            self.send(&format!("{text}\n"))
        } else {
            self.send(text)
        };
        if sent.is_err() {
            abort(
                at,
                Reason::Unwritten {
                    stream: self.name(),
                },
            );
        }
    }
}

fn sent(mut stream: impl Write, text: &str) -> io::Result<()> {
    stream.write_all(text.as_bytes())?;
    stream.flush()
}

impl Output for Stdout {
    fn name(self) -> &'static str {
        "standard output"
    }

    fn send(self, text: &str) -> io::Result<()> {
        deliver_stdout().map_err(|_| io::Error::other("an earlier write was refused"))?;
        sent(standard_output(), text)
    }

    fn send_at(self, text: &str, line: bool, at: Site) {
        if let Err(failed) = hold_stdout(text, line, at) {
            abort(
                failed,
                Reason::Unwritten {
                    stream: self.name(),
                },
            );
        }
    }
}

impl Output for Stderr {
    fn name(self) -> &'static str {
        "standard error"
    }

    fn send(self, text: &str) -> io::Result<()> {
        if diagnostics::enabled() {
            diagnostics::output(&mut standard_error(), text)
        } else {
            sent(standard_error(), text)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IoError {
    NotFound(String),
    Denied(String),
    NotText(String),
    Failed(String),
}

impl IoError {
    fn parts(&self) -> (&'static str, &str) {
        match self {
            IoError::NotFound(path) => ("NotFound", path),
            IoError::Denied(path) => ("Denied", path),
            IoError::NotText(path) => ("NotText", path),
            IoError::Failed(path) => ("Failed", path),
        }
    }
}

impl Show for IoError {
    fn show(&self, out: &mut String) {
        let (option, path) = self.parts();
        out.push_str("IoError.");
        out.push_str(option);
        out.push('(');
        path.to_string().show(out);
        out.push(')');
    }
}

fn failure(error: &io::Error, source: &str) -> IoError {
    let source = source.to_string();
    match error.kind() {
        io::ErrorKind::NotFound => IoError::NotFound(source),
        io::ErrorKind::PermissionDenied => IoError::Denied(source),
        _ => IoError::Failed(source),
    }
}

fn text(bytes: Vec<u8>, source: &str) -> Result<String, IoError> {
    String::from_utf8(bytes).map_err(|_| IoError::NotText(source.to_string()))
}

fn without_line_ending(line: &str) -> &str {
    line.strip_suffix("\r\n")
        .or_else(|| line.strip_suffix('\n'))
        .unwrap_or(line)
}

pub fn read_line(_input: Stdin, at: Site, cx: &mut Cx) -> Result<Option<String>, IoError> {
    cx.check_depth(at);
    deliver_or_abort();
    let mut bytes = Vec::new();
    cx.input()
        .read_until(b'\n', &mut bytes)
        .map_err(|error| failure(&error, STANDARD_INPUT))?;
    if bytes.is_empty() {
        return Ok(None);
    }
    let line = text(bytes, STANDARD_INPUT)?;
    Ok(Some(without_line_ending(&line).to_string()))
}

pub fn read_all(_input: Stdin, at: Site, cx: &mut Cx) -> Result<String, IoError> {
    cx.check_depth(at);
    deliver_or_abort();
    let mut bytes = Vec::new();
    cx.input()
        .read_to_end(&mut bytes)
        .map_err(|error| failure(&error, STANDARD_INPUT))?;
    text(bytes, STANDARD_INPUT)
}

pub(crate) fn deliver_or_abort() {
    if let Err(at) = deliver_stdout() {
        abort(
            at,
            Reason::Unwritten {
                stream: Stdout.name(),
            },
        );
    }
}

pub fn print<O: Output>(output: O, line: &str, at: Site, cx: &mut Cx) {
    cx.check_depth(at);
    output.send_at(line, true, at);
}

#[inline]
pub fn print_int(_out: Stdout, number: i64, conversion: Site, at: Site, cx: &mut Cx) {
    cx.check_depth(conversion);
    cx.check_depth(at);
    if let Err(failed) = crate::streams::hold_integer(number, at) {
        abort(
            failed,
            Reason::Unwritten {
                stream: Stdout.name(),
            },
        );
    }
}

pub fn write<O: Output>(output: O, text: &str, at: Site, cx: &mut Cx) {
    cx.check_depth(at);
    output.send_at(text, false, at);
}

pub fn read_file(_fs: Fs, path: &str, at: Site, cx: &mut Cx) -> Result<String, IoError> {
    cx.check_depth(at);
    deliver_or_abort();
    let bytes = fs::read(path).map_err(|error| failure(&error, path))?;
    text(bytes, path)
}

pub fn write_file(
    _fs: Fs,
    path: &str,
    contents: &str,
    at: Site,
    cx: &mut Cx,
) -> Result<(), IoError> {
    cx.check_depth(at);
    deliver_or_abort();
    fs::write(path, contents).map_err(|error| failure(&error, path))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenamePath {
    From,
    To,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveFailure {
    NotFound,
    Denied,
    Failed,
}

pub type MoveRefusal = (MoveFailure, RenamePath);

pub fn rename_file(_fs: Fs, from: &str, to: &str, at: Site, cx: &mut Cx) -> Result<(), IoError> {
    cx.check_depth(at);
    deliver_or_abort();
    move_file(Path::new(from), Path::new(to)).map_err(|(failure, named)| {
        let blamed = match named {
            RenamePath::From => from,
            RenamePath::To => to,
        }
        .to_string();
        match failure {
            MoveFailure::NotFound => IoError::NotFound(blamed),
            MoveFailure::Denied => IoError::Denied(blamed),
            MoveFailure::Failed => IoError::Failed(blamed),
        }
    })
}

pub fn move_file(from: &Path, to: &Path) -> Result<(), MoveRefusal> {
    let found =
        fs::symlink_metadata(from).map_err(|error| (looked_up(&error), RenamePath::From))?;
    if !found.file_type().is_file() {
        return Err((MoveFailure::Failed, RenamePath::From));
    }
    if fs::symlink_metadata(to).is_ok() {
        return Err((MoveFailure::Failed, RenamePath::To));
    }
    moved(from, to)
}

fn looked_up(error: &io::Error) -> MoveFailure {
    match error.kind() {
        io::ErrorKind::NotFound => MoveFailure::NotFound,
        io::ErrorKind::PermissionDenied => MoveFailure::Denied,
        _ => MoveFailure::Failed,
    }
}

fn moved(from: &Path, to: &Path) -> Result<(), MoveRefusal> {
    moves::without_replacing(from, to).map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => (MoveFailure::Failed, RenamePath::To),
        io::ErrorKind::NotFound if is_gone(from) => (MoveFailure::NotFound, RenamePath::From),
        io::ErrorKind::NotFound => (MoveFailure::NotFound, RenamePath::To),
        io::ErrorKind::PermissionDenied => (MoveFailure::Denied, RenamePath::From),
        _ => (MoveFailure::Failed, RenamePath::From),
    })
}

fn is_gone(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path), Err(error) if error.kind() == io::ErrorKind::NotFound)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn c_path(path: &Path) -> io::Result<std::ffi::CString> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
}

#[cfg(target_os = "macos")]
mod moves {
    use std::ffi::{c_char, c_int, c_uint};
    use std::io;
    use std::path::Path;

    use super::c_path;

    unsafe extern "C" {
        fn renamex_np(from: *const c_char, to: *const c_char, flags: c_uint) -> c_int;
    }

    const RENAME_EXCL: c_uint = 0x0000_0004;

    pub fn without_replacing(from: &Path, to: &Path) -> io::Result<()> {
        let (from, to) = (c_path(from)?, c_path(to)?);
        match unsafe { renamex_np(from.as_ptr(), to.as_ptr(), RENAME_EXCL) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

#[cfg(target_os = "linux")]
mod moves {
    use std::ffi::{c_char, c_int, c_uint};
    use std::io;
    use std::path::Path;

    use super::c_path;

    unsafe extern "C" {
        fn renameat2(
            from_folder: c_int,
            from: *const c_char,
            to_folder: c_int,
            to: *const c_char,
            flags: c_uint,
        ) -> c_int;
    }

    const AT_FDCWD: c_int = -100;
    const RENAME_NOREPLACE: c_uint = 1;

    pub fn without_replacing(from: &Path, to: &Path) -> io::Result<()> {
        let (from, to) = (c_path(from)?, c_path(to)?);
        let moved = unsafe {
            renameat2(
                AT_FDCWD,
                from.as_ptr(),
                AT_FDCWD,
                to.as_ptr(),
                RENAME_NOREPLACE,
            )
        };
        match moved {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod moves {
    use std::io;
    use std::path::Path;

    pub fn without_replacing(_from: &Path, _to: &Path) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::{MoveFailure, RenamePath, moved};

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Folder {
            static MADE: AtomicUsize = AtomicUsize::new(0);
            let name = format!(
                "pappaya-rt-move-{}-{}",
                std::process::id(),
                MADE.fetch_add(1, Ordering::Relaxed)
            );
            let folder = std::env::temp_dir().join(name);
            fs::create_dir(&folder).expect("a folder of its own");
            Folder(folder)
        }

        fn file(&self, name: &str, text: &str) -> PathBuf {
            let made = self.0.join(name);
            fs::write(&made, text).expect("a file the test makes");
            made
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).expect("a file the test made")
    }

    #[test]
    fn a_destination_made_after_the_lookups_is_never_replaced() {
        let folder = Folder::new();
        let from = folder.file("a.txt", "a");
        let to = folder.file("b.txt", "b");
        assert_eq!(
            moved(&from, &to),
            Err((MoveFailure::Failed, RenamePath::To))
        );
        assert_eq!((read(&from), read(&to)), ("a".to_string(), "b".to_string()));
    }

    #[test]
    fn a_source_gone_after_the_lookups_is_not_found_at_the_source() {
        let folder = Folder::new();
        let (from, to) = (folder.path("a.txt"), folder.path("b.txt"));
        assert_eq!(
            moved(&from, &to),
            Err((MoveFailure::NotFound, RenamePath::From))
        );
        let elsewhere = folder.path("no/b.txt");
        assert_eq!(
            moved(&from, &elsewhere),
            Err((MoveFailure::NotFound, RenamePath::From))
        );
        assert!(!to.exists());
    }
}
