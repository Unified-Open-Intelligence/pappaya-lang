use std::io::Read;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Output};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const HANG_BOUND: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(10);

pub fn started(command: &mut Command) -> Child {
    try_start(command).expect("the child starts")
}

pub fn try_start(command: &mut Command) -> std::io::Result<Child> {
    #[cfg(unix)]
    command.process_group(0);
    command.spawn()
}

pub struct IdleLimit {
    last_progress: Instant,
    timeout: Duration,
    most_completed: usize,
}

impl IdleLimit {
    pub fn new(start: Instant, timeout: Duration) -> Self {
        Self {
            last_progress: start,
            timeout,
            most_completed: 0,
        }
    }

    pub fn expired(&mut self, now: Instant, completed: usize) -> bool {
        if now.duration_since(self.last_progress) >= self.timeout {
            return true;
        }
        if completed > self.most_completed {
            self.most_completed = completed;
            self.last_progress = now;
        }
        false
    }
}

pub fn output(child: Child) -> Output {
    output_with_progress(child, HANG_BOUND, || 0)
}

pub fn output_with_progress(
    mut child: Child,
    timeout: Duration,
    completed: impl Fn() -> usize,
) -> Output {
    let stdout = drained(child.stdout.take());
    let stderr = drained(child.stderr.take());
    let mut limit = IdleLimit::new(Instant::now(), timeout);
    loop {
        let status = child.try_wait().expect("the child can be waited for");
        let drained = stdout.is_finished() && stderr.is_finished();
        let progress = completed();
        if limit.expired(Instant::now(), progress) {
            stop(&mut child);
            panic!("the child or its output made no progress for {timeout:?}");
        }
        if let Some(status) = status
            && drained
        {
            return Output {
                status,
                stdout: stdout.join().expect("standard output is read"),
                stderr: stderr.join().expect("standard error is read"),
            };
        }
        thread::sleep(POLL);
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
