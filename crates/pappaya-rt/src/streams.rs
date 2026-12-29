#[cfg(unix)]
mod descriptors {
    use std::ffi::{c_int, c_void};
    use std::io::{self, BufRead, Read, Write};
    use std::os::fd::{AsRawFd, BorrowedFd, RawFd};

    unsafe extern "C" {
        fn read(fd: c_int, buffer: *mut c_void, count: usize) -> isize;
        fn write(fd: c_int, buffer: *const c_void, count: usize) -> isize;
    }

    const MOST_AT_ONCE: usize = c_int::MAX as usize - 1;

    struct Descriptor(BorrowedFd<'static>);

    impl Descriptor {
        fn standard(fd: RawFd) -> Descriptor {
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

    pub fn standard_input() -> Box<dyn BufRead> {
        Box::new(io::BufReader::new(Descriptor::standard(0)))
    }

    pub fn standard_output() -> impl Write {
        Descriptor::standard(1)
    }

    pub fn standard_error() -> impl Write {
        Descriptor::standard(2)
    }
}

#[cfg(not(unix))]
mod descriptors {
    use std::io::{self, BufRead, Write};

    pub fn standard_input() -> Box<dyn BufRead> {
        Box::new(io::BufReader::new(io::stdin()))
    }

    pub fn standard_output() -> impl Write {
        io::stdout()
    }

    pub fn standard_error() -> impl Write {
        io::stderr()
    }
}

pub use descriptors::{standard_error, standard_input, standard_output};

use std::cell::RefCell;
use std::io::{self, IsTerminal, Write};

use crate::abort::{Reason, Site, abort};

const OUTPUT_BYTES: usize = 8 * 1024;

pub struct PendingOutput<S> {
    bytes: Vec<u8>,
    starts: Vec<(usize, S)>,
    immediate: bool,
}

impl<S: Copy + Eq> PendingOutput<S> {
    pub fn new(immediate: bool) -> Self {
        Self {
            bytes: Vec::new(),
            starts: Vec::new(),
            immediate,
        }
    }

    #[inline]
    pub fn send(&mut self, writer: &mut dyn Write, text: &str, line: bool, at: S) -> Result<(), S> {
        self.send_bytes(writer, text.as_bytes(), line, at)
    }

    #[inline]
    fn send_bytes(
        &mut self,
        writer: &mut dyn Write,
        bytes: &[u8],
        line: bool,
        at: S,
    ) -> Result<(), S> {
        let size = bytes.len() + usize::from(line);
        if size == 0 {
            if self.immediate {
                writer.flush().map_err(|_| at)?;
            }
            return Ok(());
        }
        if size > OUTPUT_BYTES - self.bytes.len() {
            self.deliver(writer)?;
            if size > OUTPUT_BYTES {
                writer.write_all(bytes).map_err(|_| at)?;
                if line {
                    writer.write_all(b"\n").map_err(|_| at)?;
                }
                return writer.flush().map_err(|_| at);
            }
        }
        if self.starts.last().is_none_or(|&(_, site)| site != at) {
            self.starts.push((self.bytes.len(), at));
        }
        self.bytes.extend_from_slice(bytes);
        if line {
            self.bytes.push(b'\n');
        }
        if self.immediate {
            self.deliver(writer)?;
        }
        Ok(())
    }

    fn print_int(&mut self, writer: &mut dyn Write, number: i64, at: S) -> Result<(), S> {
        const LONGEST_LINE: usize = "-9223372036854775808\n".len();
        let mut digits = [b'\n'; LONGEST_LINE];
        let mut start = LONGEST_LINE - 1;
        let mut value = number.unsigned_abs();
        loop {
            start -= 1;
            digits[start] = b'0' + (value % 10) as u8;
            value /= 10;
            if value == 0 {
                break;
            }
        }
        if number < 0 {
            start -= 1;
            digits[start] = b'-';
        }
        self.send_bytes(writer, &digits[start..], false, at)
    }

    pub fn deliver(&mut self, writer: &mut dyn Write) -> Result<(), S> {
        if self.bytes.is_empty() {
            return Ok(());
        }
        let result = self.write_pending(writer);
        self.bytes.clear();
        self.starts.clear();
        result
    }

    fn write_pending(&self, writer: &mut dyn Write) -> Result<(), S> {
        let mut sent = 0;
        while sent < self.bytes.len() {
            match writer.write(&self.bytes[sent..]) {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Ok(0) | Err(_) => {
                    let next = self.starts.partition_point(|&(start, _)| start <= sent);
                    return Err(self.starts[next - 1].1);
                }
                Ok(count) => sent += count,
            }
        }
        writer.flush().map_err(|_| self.starts[0].1)
    }
}

pub fn stdout_is_immediate() -> bool {
    !cfg!(unix) || io::stdout().is_terminal()
}

thread_local! {
    static STDOUT: RefCell<PendingOutput<Site>> = RefCell::new(PendingOutput::new(stdout_is_immediate()));
}

pub(crate) struct DeliverOnPanic;

impl Drop for DeliverOnPanic {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            return;
        }
        let refused = STDOUT.with(|out| {
            let mut out = out.try_borrow_mut().ok()?;
            out.deliver(&mut standard_output()).err()
        });
        if let Some(at) = refused {
            abort(
                at,
                Reason::Unwritten {
                    stream: "standard output",
                },
            );
        }
    }
}

pub(crate) fn hold_stdout(text: &str, line: bool, at: Site) -> Result<(), Site> {
    STDOUT.with_borrow_mut(|out| out.send(&mut standard_output(), text, line, at))
}

pub(crate) fn hold_integer(number: i64, at: Site) -> Result<(), Site> {
    STDOUT.with_borrow_mut(|out| out.print_int(&mut standard_output(), number, at))
}

pub(crate) fn deliver_stdout() -> Result<(), Site> {
    STDOUT.with_borrow_mut(|out| out.deliver(&mut standard_output()))
}

#[cfg(test)]
mod tests {
    use super::{OUTPUT_BYTES, PendingOutput};
    use std::io::{self, Write};

    #[derive(Default)]
    struct Writer {
        bytes: Vec<u8>,
        calls: usize,
        remaining: Option<usize>,
        interrupt: bool,
        flushes: usize,
        fail_flush: Option<io::ErrorKind>,
    }

    impl Write for Writer {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.calls += 1;
            if std::mem::take(&mut self.interrupt) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let limit = self.remaining.get_or_insert(usize::MAX);
            if *limit == 0 {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            let count = bytes.len().min(*limit);
            self.bytes.extend_from_slice(&bytes[..count]);
            *limit -= count;
            Ok(count)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.flushes += 1;
            match self.fail_flush.take() {
                Some(kind) => Err(kind.into()),
                None => Ok(()),
            }
        }
    }

    #[test]
    fn ten_thousand_prints_are_batched_only_off_a_terminal() {
        for terminal in [true, false] {
            let mut pending = PendingOutput::new(terminal);
            let mut out = Writer::default();
            for line in 1..=10_000 {
                pending.send(&mut out, "12345", true, line).unwrap();
                if terminal {
                    assert_eq!(out.calls, line);
                    assert_eq!(out.bytes.len(), line * 6);
                }
            }
            pending.deliver(&mut out).unwrap();
            assert_eq!(out.bytes, b"12345\n".repeat(10_000));
            if !terminal {
                assert!(out.calls <= 60_000_usize.div_ceil(OUTPUT_BYTES) + 1);
            }
        }
    }

    #[test]
    fn integer_lines_match_rust_across_signs_digit_boundaries_and_batches() {
        use std::fmt::Write;

        let mut expected = String::new();
        let mut pending = PendingOutput::new(false);
        let mut out = Writer::default();
        let edges = [i64::MIN, i64::MAX].into_iter();
        let powers = (0..=18).flat_map(|power| {
            let n = 10_i64.pow(power);
            [n - 1, n, n + 1, -n + 1, -n, -n - 1]
        });
        for number in edges.chain(powers).chain(-10_000..=10_000) {
            writeln!(expected, "{number}").unwrap();
            pending.print_int(&mut out, number, 1).unwrap();
        }
        pending.deliver(&mut out).unwrap();
        assert_eq!(out.bytes, expected.as_bytes());
    }

    #[test]
    fn a_short_write_reports_the_first_undelivered_byte_and_never_replays_it() {
        for (limit, at) in [(0, 1), (2, 1), (3, 2), (4, 2), (5, 3)] {
            let mut pending = PendingOutput::new(false);
            let mut out = Writer {
                remaining: Some(limit),
                interrupt: true,
                ..Writer::default()
            };
            pending.send(&mut out, "", false, 0).unwrap();
            pending.send(&mut out, "ab", true, 1).unwrap();
            pending.send(&mut out, "é", false, 2).unwrap();
            pending.send(&mut out, "c", false, 3).unwrap();
            assert_eq!(out.calls, 0);
            assert_eq!(pending.deliver(&mut out), Err(at));
            assert_eq!(out.bytes, "ab\néc".as_bytes()[..limit]);
            let attempts = out.calls;
            assert_eq!(pending.deliver(&mut out), Ok(()));
            assert_eq!(out.calls, attempts);
        }
    }

    #[test]
    fn a_full_buffer_waits_for_the_next_print() {
        let half = "x".repeat(OUTPUT_BYTES / 2);
        let mut pending = PendingOutput::new(false);
        let mut out = Writer::default();
        pending.send(&mut out, &half, false, 1).unwrap();
        pending.send(&mut out, &half, false, 2).unwrap();
        assert_eq!(out.calls, 0);
        pending.send(&mut out, "y", false, 3).unwrap();
        assert_eq!((out.calls, out.bytes.len()), (1, OUTPUT_BYTES));
        pending.deliver(&mut out).unwrap();
        assert_eq!(out.calls, 2);
        assert_eq!(out.bytes, format!("{half}{half}y").as_bytes());
    }

    #[test]
    fn an_immediate_stream_gets_every_print_and_blames_its_own_flush() {
        let mut pending = PendingOutput::new(true);
        let mut out = Writer::default();
        pending.send(&mut out, "a", false, 1).unwrap();
        assert_eq!((out.calls, out.bytes.as_slice()), (1, b"a".as_slice()));
        out.fail_flush = Some(io::ErrorKind::BrokenPipe);
        assert_eq!(pending.send(&mut out, "b", false, 2), Err(2));
    }

    #[test]
    fn an_empty_write_flushes_an_immediate_stream_only() {
        for (immediate, expected) in [(true, Err(1)), (false, Ok(()))] {
            let mut pending = PendingOutput::new(immediate);
            let mut out = Writer {
                fail_flush: Some(io::ErrorKind::BrokenPipe),
                ..Writer::default()
            };
            assert_eq!(pending.send(&mut out, "", false, 1), expected);
        }
    }

    #[test]
    fn an_interrupted_flush_is_a_failure_and_is_not_made_again() {
        let mut pending = PendingOutput::new(true);
        let mut out = Writer {
            fail_flush: Some(io::ErrorKind::Interrupted),
            ..Writer::default()
        };
        assert_eq!(pending.send(&mut out, "a", true, 1), Err(1));
        assert_eq!((out.flushes, out.bytes.as_slice()), (1, b"a\n".as_slice()));
    }

    #[test]
    fn a_flush_error_belongs_to_the_first_pending_print() {
        let mut pending = PendingOutput::new(false);
        let mut out = Writer::default();
        pending.send(&mut out, "ok", true, 1).unwrap();
        pending.deliver(&mut out).unwrap();
        pending.send(&mut out, "next", true, 2).unwrap();
        pending.send(&mut out, "last", true, 3).unwrap();
        out.fail_flush = Some(io::ErrorKind::BrokenPipe);
        assert_eq!(pending.deliver(&mut out), Err(2));
    }

    #[test]
    fn a_large_write_keeps_the_order_and_the_right_failure_site() {
        let large = "x".repeat(OUTPUT_BYTES + 1);
        for (limit, expected) in [(2, Err(7)), (3, Err(8)), (usize::MAX, Ok(()))] {
            let mut pending = PendingOutput::new(false);
            let mut out = Writer {
                remaining: Some(limit),
                ..Writer::default()
            };
            pending.send(&mut out, "abc", false, 7).unwrap();
            assert_eq!(pending.send(&mut out, &large, true, 8), expected);
            if expected.is_ok() {
                pending.deliver(&mut out).unwrap();
                assert_eq!(out.bytes, format!("abc{large}\n").as_bytes());
            }
        }
    }
}
