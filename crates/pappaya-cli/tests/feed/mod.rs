use std::io::{self, ErrorKind, Write};
use std::process::{Child, Output};
use std::thread;

pub fn output(mut child: Child, input: &[u8]) -> Output {
    let mut stdin = child.stdin.take().expect("a pipe to standard input");
    thread::scope(|scope| {
        let writer = scope.spawn(move || ignore_broken_pipe(stdin.write_all(input)));
        let output = child.wait_with_output().expect("the child finishes");
        writer
            .join()
            .expect("the input writer finishes")
            .expect("the input is written, or left unread by a child that stopped reading");
        output
    })
}

pub fn ignore_broken_pipe(written: io::Result<()>) -> io::Result<()> {
    match written {
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(()),
        other => other,
    }
}
