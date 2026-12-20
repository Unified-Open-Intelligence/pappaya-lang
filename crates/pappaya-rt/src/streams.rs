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
