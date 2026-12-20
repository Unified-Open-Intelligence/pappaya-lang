use std::io::Read;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Output};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const HANG_BOUND: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(10);

pub fn started(command: &mut Command) -> Child {
    #[cfg(unix)]
    command.process_group(0);
    command.spawn().expect("the child starts")
}

pub fn output(mut child: Child) -> Output {
    let stdout = drained(child.stdout.take());
    let stderr = drained(child.stderr.take());
    let deadline = Instant::now() + HANG_BOUND;
    let mut status = None;
    while status.is_none() || !stdout.is_finished() || !stderr.is_finished() {
        if status.is_none() {
            status = child.try_wait().expect("the child can be waited for");
        }
        if Instant::now() > deadline {
            stop(&mut child);
            panic!("the child or its output was still open after {HANG_BOUND:?}");
        }
        thread::sleep(POLL);
    }
    Output {
        status: status.expect("the child has ended"),
        stdout: stdout.join().expect("standard output is read"),
        stderr: stderr.join().expect("standard error is read"),
    }
}

fn drained(stream: Option<impl Read + Send + 'static>) -> JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut stream) = stream {
            stream
                .read_to_end(&mut bytes)
                .expect("the child's stream is read");
        }
        bytes
    })
}

#[cfg(unix)]
fn stop(child: &mut Child) {
    let group = i32::try_from(child.id()).expect("a process id");
    let killed = unsafe { libc::kill(-group, libc::SIGKILL) } == 0;
    let already_gone = std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
    assert!(killed || already_gone, "group {group} could not be killed");
    child.wait().expect("the stopped child is reaped");
}

#[cfg(not(unix))]
fn stop(child: &mut Child) {
    child.kill().expect("the hung child is stopped");
    child.wait().expect("the stopped child is reaped");
}
