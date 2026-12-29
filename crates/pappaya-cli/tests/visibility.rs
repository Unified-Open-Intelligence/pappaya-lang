mod bounded;
mod command;
mod common;

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use common::{Scratch, text};
use pappaya_cli::conformance::{Expectation, Header, parse_expectation};
use pappaya_interp::Stream;
use pappaya_rust::build::CACHE_VARIABLE;

const SPEC: &str = "spec/pappaya-v0.md";
const TABLE_HEADER: &str = "| When | Rule | Cases |";
const TABLE_ROWS: usize = 9;
const ABORT_STATUS: i32 = 2;
const GATE_BOUND: Duration = Duration::from_secs(10);
const RUN_BOUND: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(10);
const PROMPT_CASE: &str = "r18-handles/prompt-before-input";
const PROMPT: &[u8] = b"name? ";
const TERMINAL_CASE: &str = "r18-handles/lines-on-a-terminal";
const ON_A_TERMINAL: &[u8] = b"one\r\ntwo\r\nthree";
const LINES_ON_A_TERMINAL: &[u8] = b"one\r\ntwo\r\n";
const KEEP_WAITING: &str = "wait";
const FILE_CASE: &str = "r18-handles/output-before-file";
const FILE_NAME: &str = "note.txt";
const FILE_TEXT: &str = "kept";
const BEFORE_WRITE: &[u8] = b"before write ";
const BEFORE_READ: &[u8] = b"before write before read ";
const NOT_OPEN_CASE: &str = "r18-handles/output-not-open";
const WITH_STDOUT_NOT_OPEN: &[u8] = b"still seen\nerror: done\n";
const PRECEDENCE_CASE: &str = "r18-handles/undelivered-output-before-overflow";
const UNDELIVERED_PRINT: &str = "print(out, \"lost\")";
const LATER_FAILURE_CASE: &str = "r18-handles/undelivered-output-after-delivered-output";
const DELIVERED: &[u8] = b"first\n";
const FILE_SIZE_LIMIT: u64 = 4096;
const LATER_PRINT: &str = "print(out, \"second\")";
const UNWRITABLE_REPORT_CASE: &str = "r19-exit/abort-report-cannot-be-written";
const MANY_PRINTS: &str = "here/many-prints";
const BUFFER_BYTES: usize = 8192;
const QUIET: Duration = Duration::from_millis(500);
const TEXT_PROMPT: &str = "here/prompt-before-text";
const RENAME: &str = "here/output-before-rename";
const DEEP_PRINT: &str = "here/print-at-the-depth-limit";
const PART_OF_A_LINE: &str = "here/part-of-a-line";
const MANY_INTEGERS: &str = "here/many-integers";
const PROGRAMS: [(&str, &str); 6] = [
    (
        MANY_INTEGERS,
        "function main(out: Stdout) {
    var n = 0;
    while n < 5000 {
        print(out, to_string(7));
        n = n + 1;
    }
    while true {
    }
}
",
    ),
    (
        PART_OF_A_LINE,
        "function main(out: Stdout) {
    write(out, \"two\");
    while true {
    }
}
",
    ),
    (
        MANY_PRINTS,
        "function main(out: Stdout) {
    var n = 0;
    while n < 5000 {
        print(out, \"x\");
        n = n + 1;
    }
    while true {
    }
}
",
    ),
    (
        TEXT_PROMPT,
        "function main(input: Stdin, out: Stdout) {
    write(out, \"name? \");
    match read_all(input) {
        Ok(all) => {
            write(out, all);
        }
        Err(_) => {
        }
    }
}
",
    ),
    (
        RENAME,
        "function main(out: Stdout, fs: Fs) {
    print(out, \"lost\");
    match rename_file(fs, \"from.txt\", \"to.txt\") {
        Ok(_) => {
        }
        Err(_) => {
        }
    }
}
",
    ),
    (
        DEEP_PRINT,
        "function down(n: Int, out: Stdout) {
    if n == 1 {
        print(out, to_string(7));
    } else {
        down(n - 1, out);
    }
}

function main(out: Stdout) {
    down(9999, out);
}
",
    ),
];

struct Visible {
    case: &'static str,
    output: &'static str,
}

const CASES: [Visible; 13] = [
    Visible {
        case: "r18-handles/held-output-keeps-its-order",
        output: "abc\nd",
    },
    Visible {
        case: TERMINAL_CASE,
        output: "one\ntwo\nthree",
    },
    Visible {
        case: PROMPT_CASE,
        output: "name? hello Ada\n",
    },
    Visible {
        case: "r18-handles/output-before-error-stream",
        output: "out one err one\nout two\nerr two",
    },
    Visible {
        case: FILE_CASE,
        output: "before write before read kept\n",
    },
    Visible {
        case: "r19-exit/output-before-abort",
        output: "partial",
    },
    Visible {
        case: "r19-exit/output-before-value",
        output: "partial 7\n",
    },
    Visible {
        case: "r19-exit/output-before-error-line",
        output: "partialerror: stopped\n",
    },
    Visible {
        case: "r18-handles/undelivered-output-at-first-write",
        output: "",
    },
    Visible {
        case: LATER_FAILURE_CASE,
        output: "first\nsecond\n",
    },
    Visible {
        case: PRECEDENCE_CASE,
        output: "",
    },
    Visible {
        case: UNWRITABLE_REPORT_CASE,
        output: "kept\n",
    },
    Visible {
        case: NOT_OPEN_CASE,
        output: "discarded when not open\nstill seen\nerror: done\n",
    },
];

enum Engine {
    Interpreter,
    Native(PathBuf),
}

impl Engine {
    fn name(&self) -> &'static str {
        match self {
            Engine::Interpreter => "pappaya run",
            Engine::Native(_) => "the native binary",
        }
    }
}

struct Report {
    code: String,
    line: u32,
    col: u32,
}

struct Ending {
    status: i32,
    report: Option<Report>,
}

struct Seen {
    status: ExitStatus,
    bytes: Vec<u8>,
}

struct Running {
    child: Child,
    ended: bool,
}

impl Running {
    fn start(mut command: Command) -> Running {
        let child = bounded::started(&mut command);
        drop(command);
        Running {
            child,
            ended: false,
        }
    }

    fn input(&mut self) -> std::process::ChildStdin {
        self.child.stdin.take().expect("a piped standard input")
    }

    fn is_running(&mut self) -> bool {
        self.child
            .try_wait()
            .expect("the program can be waited for")
            .is_none()
    }

    fn ended_by(&mut self, deadline: Instant) -> ExitStatus {
        loop {
            if let Some(status) = self
                .child
                .try_wait()
                .expect("the program can be waited for")
            {
                self.ended = true;
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "the program was still running after its bound"
            );
            thread::sleep(POLL);
        }
    }
}

#[cfg(unix)]
fn killed(child: &mut Child) {
    if let Ok(group) = i32::try_from(child.id()) {
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }
}

#[cfg(not(unix))]
fn killed(child: &mut Child) {
    let _ = child.kill();
}

impl Drop for Running {
    fn drop(&mut self) {
        if !self.ended {
            killed(&mut self.child);
            let _ = self.child.wait();
        }
    }
}

struct Watched {
    chunks: Receiver<io::Result<Vec<u8>>>,
    bytes: Vec<u8>,
    ends_with: Option<i32>,
}

impl Watched {
    fn new(mut stream: impl Read + Send + 'static, ends_with: Option<i32>) -> Watched {
        let (sender, chunks) = mpsc::channel();
        thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            loop {
                let read = match stream.read(&mut chunk) {
                    Ok(0) => return,
                    Ok(count) => Ok(chunk[..count].to_vec()),
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error) => Err(error),
                };
                let failed = read.is_err();
                if sender.send(read).is_err() || failed {
                    return;
                }
            }
        });
        Watched {
            chunks,
            bytes: Vec::new(),
            ends_with,
        }
    }

    fn more(&mut self, deadline: Instant) -> bool {
        match self
            .chunks
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        {
            Ok(Ok(chunk)) => {
                self.bytes.extend(chunk);
                true
            }
            Ok(Err(error))
                if self.ends_with.is_some() && error.raw_os_error() == self.ends_with =>
            {
                false
            }
            Ok(Err(error)) => panic!("the output cannot be read: {error}"),
            Err(RecvTimeoutError::Disconnected) => false,
            Err(RecvTimeoutError::Timeout) => panic!(
                "no more output arrived within its bound after {:?}",
                text(&self.bytes)
            ),
        }
    }

    fn arrived(&mut self, expected: &[u8], bound: Duration) {
        let deadline = Instant::now() + bound;
        while self.bytes.len() < expected.len() {
            assert!(
                self.more(deadline),
                "the output ended at {:?}, before {:?}",
                text(&self.bytes),
                text(expected)
            );
        }
        assert_eq!(text(&self.bytes), text(expected));
    }

    fn until_closed(&mut self, deadline: Instant) {
        while self.more(deadline) {}
    }
}

fn repo_root() -> PathBuf {
    std::path::absolute(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .expect("an absolute repository root")
}

fn runtime_cache() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache")
}

fn output_of(case: &str) -> &'static [u8] {
    CASES
        .iter()
        .find(|visible| visible.case == case)
        .unwrap_or_else(|| panic!("{case} is not a visibility case"))
        .output
        .as_bytes()
}

fn header(case: &str) -> Header {
    let file = repo_root()
        .join("conformance")
        .join(case)
        .with_extension("expect");
    parse_expectation(&fs::read_to_string(&file).expect("the case's expectation"))
        .unwrap_or_else(|reason| panic!("{}: {reason}", file.display()))
}

fn ending(header: &Header) -> Ending {
    match &header.expect {
        Expectation::Exit(status) => Ending {
            status: i32::from(*status),
            report: None,
        },
        Expectation::Abort(code) => Ending {
            status: ABORT_STATUS,
            report: (header.setup.closed != Some(Stream::Stderr)).then(|| {
                let (line, col) = header.at.expect("an abort case names its place");
                Report {
                    code: code.id().to_string(),
                    line,
                    col,
                }
            }),
        },
        Expectation::Error(_) | Expectation::Fix(_) | Expectation::Value(_) => {
            panic!("a visibility case runs to its end")
        }
    }
}

fn source(case: &str) -> String {
    if let Some((_, program)) = PROGRAMS.iter().find(|(name, _)| *name == case) {
        return program.to_string();
    }
    let file = repo_root()
        .join("conformance")
        .join(case)
        .with_extension("papx");
    fs::read_to_string(file).expect("the case's program")
}

fn place_of(case: &str, call: &str) -> (u32, u32) {
    source(case)
        .lines()
        .enumerate()
        .find_map(|(index, line)| {
            line.find(call).map(|at| {
                (
                    u32::try_from(index + 1).expect("a short program"),
                    u32::try_from(at + 1).expect("a short line"),
                )
            })
        })
        .unwrap_or_else(|| panic!("{case} has no {call}"))
}

fn file_name(case: &str) -> String {
    let (_, name) = case.rsplit_once('/').expect("a case inside a rule folder");
    format!("{name}.papx")
}

fn placed(case: &str, scratch: &Scratch, folder: &str) -> PathBuf {
    scratch.file(&format!("{folder}/{}", file_name(case)), &source(case))
}

fn built(case: &str, scratch: &Scratch) -> Engine {
    let program = placed(case, scratch, &format!("build/{}", case.replace('/', "-")));
    let folder = program.parent().expect("the build folder");
    let binary = folder.join("program");
    let mut command = command::pappaya();
    command
        .current_dir(folder)
        .env(CACHE_VARIABLE, runtime_cache())
        .arg("build")
        .arg(program.file_name().expect("the program's file name"))
        .arg("-o")
        .arg(&binary)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = bounded::output(bounded::started(&mut command));
    assert!(
        output.status.success(),
        "pappaya build {case}: {}",
        text(&output.stderr)
    );
    Engine::Native(binary)
}

fn engines(case: &str, scratch: &Scratch) -> [Engine; 2] {
    [Engine::Interpreter, built(case, scratch)]
}

fn launched(
    engine: &Engine,
    case: &str,
    scratch: &Scratch,
    folder: &str,
    args: &[&str],
) -> (PathBuf, Command) {
    let program = placed(case, scratch, folder);
    let folder = program.parent().expect("the run folder").to_path_buf();
    let name = program.file_name().expect("the program's file name");
    let mut command = match engine {
        Engine::Interpreter => {
            let mut command = command::pappaya();
            command.arg("run").arg(name);
            command
        }
        Engine::Native(binary) => command::colourless(Command::new(binary)),
    };
    command.args(args).current_dir(&folder);
    (folder, command)
}

fn refusing(folder: &Path) -> Stdio {
    let sink = folder.with_extension("sink");
    fs::write(&sink, "").expect("an empty file");
    Stdio::from(fs::File::open(&sink).expect("a file open only for reading"))
}

fn given(folder: &Path, input: &str) -> Stdio {
    let file = folder.with_extension("stdin");
    fs::write(&file, input).expect("standard input");
    Stdio::from(fs::File::open(&file).expect("standard input"))
}

fn one_pipe(command: &mut Command) -> io::PipeReader {
    let (reader, writer) = io::pipe().expect("a pipe");
    command
        .stdout(Stdio::from(writer.try_clone().expect("a second writer")))
        .stderr(Stdio::from(writer));
    reader
}

fn ran(command: Command, stream: impl Read + Send + 'static, ends_with: Option<i32>) -> Seen {
    let deadline = Instant::now() + RUN_BOUND;
    let mut running = Running::start(command);
    let mut watched = Watched::new(stream, ends_with);
    watched.until_closed(deadline);
    let status = running.ended_by(deadline);
    Seen {
        status,
        bytes: watched.bytes,
    }
}

fn joined(engine: &Engine, case: &str, scratch: &Scratch, folder: &str) -> Seen {
    let setup = header(case).setup;
    let (folder, mut command) = launched(engine, case, scratch, folder, &[]);
    command.stdin(given(&folder, &setup.stdin));
    let reader = match setup.closed {
        Some(closed) => {
            let (reader, writer) = io::pipe().expect("a pipe");
            let (stdout, stderr) = match closed {
                Stream::Stdout => (refusing(&folder), Stdio::from(writer)),
                Stream::Stderr => (Stdio::from(writer), refusing(&folder)),
            };
            command.stdout(stdout).stderr(stderr);
            reader
        }
        None => one_pipe(&mut command),
    };
    ran(command, reader, None)
}

fn differences(seen: &Seen, case: &str, output: &[u8], ending: &Ending) -> Vec<String> {
    let mut found = Vec::new();
    if seen.status.code() != Some(ending.status) {
        found.push(format!(
            "status {:?}, not {}",
            seen.status.code(),
            ending.status
        ));
    }
    let Some(after) = seen.bytes.strip_prefix(output) else {
        found.push(format!(
            "{:?} does not start with {:?}",
            text(&seen.bytes),
            text(output)
        ));
        return found;
    };
    let after = text(after);
    let file = file_name(case);
    let reports = after
        .lines()
        .filter(|line| line.starts_with(&format!("{file}:")))
        .count();
    match &ending.report {
        None if !after.is_empty() => found.push(format!("{after:?} follows the output")),
        None => {}
        Some(report) => {
            let heading = format!("{file}:{}:{}: {} ", report.line, report.col, report.code);
            if !after.starts_with(&heading) || reports != 1 {
                found.push(format!(
                    "{after:?} follows the output, not one report that starts {heading:?}"
                ));
            }
        }
    }
    found
}

fn held_to(seen: &Seen, case: &str, output: &[u8], ending: &Ending, engine: &Engine) {
    let found = differences(seen, case, output, ending);
    assert!(
        found.is_empty(),
        "{case} under {}: {}",
        engine.name(),
        found.join("; ")
    );
}

fn table_rows() -> Vec<String> {
    let spec = fs::read_to_string(repo_root().join(SPEC)).expect("the spec");
    let mut lines = spec.lines().skip_while(|line| *line != TABLE_HEADER);
    assert_eq!(
        lines.next(),
        Some(TABLE_HEADER),
        "the visibility table is in {SPEC}"
    );
    lines
        .skip(1)
        .take_while(|line| line.starts_with('|'))
        .map(str::to_string)
        .collect()
}

fn named_cases(row: &str) -> Vec<String> {
    let cells: Vec<&str> = row.split('|').map(str::trim).collect();
    let [_, _, _, cases, _] = cells.as_slice() else {
        panic!("a visibility row has three cells: {row}");
    };
    cases
        .split(", ")
        .map(|case| {
            let case = case.trim_matches('`');
            match case.split_once('/') {
                Some(("h", name)) => format!("r18-handles/{name}"),
                Some(("x", name)) => format!("r19-exit/{name}"),
                _ => panic!("`{case}` names no folder the table knows"),
            }
        })
        .collect()
}

#[cfg(unix)]
fn named_pipe(path: &Path) {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).expect("a path without NUL");
    let made = unsafe { libc::mkfifo(name.as_ptr(), 0o600) } == 0;
    assert!(
        made,
        "no named pipe at {}: {}",
        path.display(),
        io::Error::last_os_error()
    );
}

fn within<T: Send + 'static>(what: &str, work: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver
        .recv_timeout(GATE_BOUND)
        .unwrap_or_else(|_| panic!("{what} did not happen within {GATE_BOUND:?}"))
}

#[test]
fn every_row_of_the_table_names_cases_and_every_case_is_run_here() {
    let rows = table_rows();
    assert_eq!(rows.len(), TABLE_ROWS, "{rows:#?}");
    let mut named = BTreeSet::new();
    for row in &rows {
        let cases = named_cases(row);
        assert!(!cases.is_empty(), "{row}");
        for case in cases {
            assert!(named.insert(case.clone()), "{case} is named twice");
        }
    }
    let here: BTreeSet<String> = CASES
        .iter()
        .map(|visible| visible.case.to_string())
        .collect();
    assert_eq!(named, here);
}

#[test]
fn each_case_writes_its_bytes_in_order_on_one_pipe_in_both_engines() {
    let scratch = Scratch::new();
    let differences: Vec<String> = thread::scope(|scope| {
        let runs: Vec<_> = CASES
            .iter()
            .enumerate()
            .map(|(index, visible)| {
                let scratch = &scratch;
                scope.spawn(move || {
                    let ending = ending(&header(visible.case));
                    engines(visible.case, scratch)
                        .iter()
                        .enumerate()
                        .flat_map(|(run, engine)| {
                            let folder = format!("run-{index}-{run}");
                            let seen = joined(engine, visible.case, scratch, &folder);
                            differences(&seen, visible.case, visible.output.as_bytes(), &ending)
                                .into_iter()
                                .map(|found| {
                                    format!("{} under {}: {found}", visible.case, engine.name())
                                })
                                .collect::<Vec<_>>()
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        runs.into_iter()
            .flat_map(|run| run.join().expect("a case runs"))
            .collect()
    });
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn an_undelivered_print_outranks_a_later_overflow_in_both_engines() {
    let scratch = Scratch::new();
    let (line, col) = place_of(PRECEDENCE_CASE, UNDELIVERED_PRINT);
    let ending = Ending {
        status: ABORT_STATUS,
        report: Some(Report {
            code: "R0005".to_string(),
            line,
            col,
        }),
    };
    for (run, engine) in engines(PRECEDENCE_CASE, &scratch).iter().enumerate() {
        let seen = joined(
            engine,
            PRECEDENCE_CASE,
            &scratch,
            &format!("overflow-{run}"),
        );
        held_to(&seen, PRECEDENCE_CASE, b"", &ending, engine);
        assert!(
            !text(&seen.bytes).contains("R0001"),
            "under {}",
            engine.name()
        );
    }
}

#[test]
fn an_abort_whose_report_cannot_be_written_still_exits_2_in_both_engines() {
    let scratch = Scratch::new();
    let ending = Ending {
        status: ABORT_STATUS,
        report: None,
    };
    for (run, engine) in engines(UNWRITABLE_REPORT_CASE, &scratch).iter().enumerate() {
        let seen = joined(
            engine,
            UNWRITABLE_REPORT_CASE,
            &scratch,
            &format!("unwritten-{run}"),
        );
        held_to(
            &seen,
            UNWRITABLE_REPORT_CASE,
            output_of(UNWRITABLE_REPORT_CASE),
            &ending,
            engine,
        );
    }
}

#[test]
fn the_prompt_arrives_before_the_input_is_written_in_both_engines() {
    let scratch = Scratch::new();
    let header = header(PROMPT_CASE);
    for (run, engine) in engines(PROMPT_CASE, &scratch).iter().enumerate() {
        let (_, mut command) =
            launched(engine, PROMPT_CASE, &scratch, &format!("prompt-{run}"), &[]);
        command.stdin(Stdio::piped());
        let reader = one_pipe(&mut command);
        let deadline = Instant::now() + RUN_BOUND;
        let mut running = Running::start(command);
        let mut watched = Watched::new(reader, None);
        let mut input = running.input();
        watched.arrived(PROMPT, GATE_BOUND);
        input
            .write_all(header.setup.stdin.as_bytes())
            .expect("the answer is written");
        drop(input);
        watched.until_closed(deadline);
        let seen = Seen {
            status: running.ended_by(deadline),
            bytes: watched.bytes,
        };
        held_to(
            &seen,
            PROMPT_CASE,
            output_of(PROMPT_CASE),
            &ending(&header),
            engine,
        );
    }
}

#[cfg(unix)]
static NAMING: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(unix)]
fn terminal() -> (fs::File, fs::File) {
    use std::ffi::{CStr, OsStr};
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::OpenOptionsExt;
    let opened = |path: &Path| {
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY)
            .open(path)
            .unwrap_or_else(|error| panic!("{} cannot be opened: {error}", path.display()))
    };
    let leader = opened(Path::new("/dev/ptmx"));
    let fd = leader.as_raw_fd();
    let unlocked = unsafe { libc::grantpt(fd) == 0 && libc::unlockpt(fd) == 0 };
    assert!(
        unlocked,
        "the terminal cannot be unlocked: {}",
        io::Error::last_os_error()
    );
    let naming = NAMING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let name = unsafe { libc::ptsname(fd) };
    assert!(
        !name.is_null(),
        "the terminal has no name: {}",
        io::Error::last_os_error()
    );
    let follower = PathBuf::from(OsStr::from_bytes(
        unsafe { CStr::from_ptr(name) }.to_bytes(),
    ));
    drop(naming);
    (leader, opened(&follower))
}

#[cfg(unix)]
fn on_a_terminal(
    engine: &Engine,
    case: &str,
    scratch: &Scratch,
    folder: &str,
    args: &[&str],
) -> (Command, fs::File) {
    let (leader, follower) = terminal();
    let (_, mut command) = launched(engine, case, scratch, folder, args);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(follower.try_clone().expect("a second end")))
        .stderr(Stdio::from(follower));
    (command, leader)
}

#[cfg(unix)]
#[test]
fn each_line_reaches_a_terminal_at_its_newline_while_the_program_runs_in_both_engines() {
    let scratch = Scratch::new();
    for (run, engine) in engines(TERMINAL_CASE, &scratch).iter().enumerate() {
        let (command, leader) = on_a_terminal(
            engine,
            TERMINAL_CASE,
            &scratch,
            &format!("waiting-{run}"),
            &[KEEP_WAITING],
        );
        let mut running = Running::start(command);
        let mut watched = Watched::new(leader, Some(libc::EIO));
        watched.arrived(LINES_ON_A_TERMINAL, GATE_BOUND);
        assert!(
            running.is_running(),
            "under {} the program ended instead of waiting",
            engine.name()
        );
        drop(running);
        let (command, leader) = on_a_terminal(
            engine,
            TERMINAL_CASE,
            &scratch,
            &format!("terminal-{run}"),
            &[],
        );
        let seen = ran(command, leader, Some(libc::EIO));
        let ending = Ending {
            status: 0,
            report: None,
        };
        held_to(&seen, TERMINAL_CASE, ON_A_TERMINAL, &ending, engine);
    }
}

#[cfg(unix)]
#[test]
fn part_of_a_line_reaches_a_terminal_while_the_program_runs_in_both_engines() {
    let scratch = Scratch::new();
    for (run, engine) in engines(PART_OF_A_LINE, &scratch).iter().enumerate() {
        let (command, leader) = on_a_terminal(
            engine,
            PART_OF_A_LINE,
            &scratch,
            &format!("part-{run}"),
            &[],
        );
        let mut running = Running::start(command);
        let mut watched = Watched::new(leader, Some(libc::EIO));
        watched.arrived(b"two", GATE_BOUND);
        assert!(running.is_running(), "under {}", engine.name());
    }
}

#[cfg(unix)]
#[test]
fn each_file_operation_waits_for_the_output_before_it_in_both_engines() {
    let scratch = Scratch::new();
    let header = header(FILE_CASE);
    for (run, engine) in engines(FILE_CASE, &scratch).iter().enumerate() {
        let (folder, mut command) =
            launched(engine, FILE_CASE, &scratch, &format!("file-{run}"), &[]);
        let gated = folder.join(FILE_NAME);
        named_pipe(&gated);
        command.stdin(Stdio::null());
        let reader = one_pipe(&mut command);
        let deadline = Instant::now() + RUN_BOUND;
        let mut running = Running::start(command);
        let mut watched = Watched::new(reader, None);
        watched.arrived(BEFORE_WRITE, GATE_BOUND);
        let reading = gated.clone();
        let written = within("the program's file write", move || {
            fs::read_to_string(reading).expect("the program's file write is read")
        });
        assert_eq!(written, FILE_TEXT, "under {}", engine.name());
        watched.arrived(BEFORE_READ, GATE_BOUND);
        within("the program's file read", move || {
            fs::write(gated, FILE_TEXT).expect("the program's file read is fed")
        });
        watched.until_closed(deadline);
        let seen = Seen {
            status: running.ended_by(deadline),
            bytes: watched.bytes,
        };
        held_to(
            &seen,
            FILE_CASE,
            output_of(FILE_CASE),
            &ending(&header),
            engine,
        );
    }
}

#[cfg(unix)]
#[test]
fn a_pipe_gets_whole_buffers_while_the_program_computes_in_both_engines() {
    let scratch = Scratch::new();
    for (case, line) in [(MANY_PRINTS, b"x\n"), (MANY_INTEGERS, b"7\n")] {
        for (run, engine) in engines(case, &scratch).iter().enumerate() {
            let (_, mut command) = launched(engine, case, &scratch, &format!("many-{run}"), &[]);
            command.stdin(Stdio::null());
            let reader = one_pipe(&mut command);
            let mut running = Running::start(command);
            let mut watched = Watched::new(reader, None);
            watched.arrived(&line.repeat(BUFFER_BYTES / line.len()), GATE_BOUND);
            let more = watched.chunks.recv_timeout(QUIET);
            assert!(
                matches!(more, Err(RecvTimeoutError::Timeout)),
                "{case} under {} wrote past its buffer: {more:?}",
                engine.name()
            );
            assert!(running.is_running(), "{case} under {}", engine.name());
        }
    }
}

#[test]
fn a_prompt_arrives_before_the_whole_input_is_read_in_both_engines() {
    let scratch = Scratch::new();
    for (run, engine) in engines(TEXT_PROMPT, &scratch).iter().enumerate() {
        let (_, mut command) = launched(engine, TEXT_PROMPT, &scratch, &format!("text-{run}"), &[]);
        command.stdin(Stdio::piped());
        let reader = one_pipe(&mut command);
        let deadline = Instant::now() + RUN_BOUND;
        let mut running = Running::start(command);
        let mut watched = Watched::new(reader, None);
        let mut input = running.input();
        watched.arrived(PROMPT, GATE_BOUND);
        input.write_all(b"Ada\nLin").expect("the text is written");
        drop(input);
        watched.until_closed(deadline);
        assert_eq!(running.ended_by(deadline).code(), Some(0));
        assert_eq!(
            text(&watched.bytes),
            "name? Ada\nLin",
            "under {}",
            engine.name()
        );
    }
}

#[test]
fn a_refused_print_stops_the_program_before_a_rename_in_both_engines() {
    let scratch = Scratch::new();
    let (line, col) = place_of(RENAME, UNDELIVERED_PRINT);
    let ending = Ending {
        status: ABORT_STATUS,
        report: Some(Report {
            code: "R0005".to_string(),
            line,
            col,
        }),
    };
    for (run, engine) in engines(RENAME, &scratch).iter().enumerate() {
        let (folder, mut command) =
            launched(engine, RENAME, &scratch, &format!("rename-{run}"), &[]);
        fs::write(folder.join("from.txt"), "kept").expect("the file to rename");
        let (reader, writer) = io::pipe().expect("a pipe");
        command
            .stdin(Stdio::null())
            .stdout(refusing(&folder))
            .stderr(Stdio::from(writer));
        let seen = ran(command, reader, None);
        held_to(&seen, RENAME, b"", &ending, engine);
        assert!(folder.join("from.txt").exists(), "under {}", engine.name());
        assert!(!folder.join("to.txt").exists(), "under {}", engine.name());
    }
}

#[test]
fn a_print_at_the_depth_limit_stops_at_its_conversion_in_both_engines() {
    let scratch = Scratch::new();
    let (line, col) = place_of(DEEP_PRINT, "to_string(7)");
    let ending = Ending {
        status: ABORT_STATUS,
        report: Some(Report {
            code: "R0004".to_string(),
            line,
            col,
        }),
    };
    for (run, engine) in engines(DEEP_PRINT, &scratch).iter().enumerate() {
        let (_, mut command) = launched(engine, DEEP_PRINT, &scratch, &format!("deep-{run}"), &[]);
        command.stdin(Stdio::null());
        let reader = one_pipe(&mut command);
        let seen = ran(command, reader, None);
        held_to(&seen, DEEP_PRINT, b"", &ending, engine);
    }
}

#[cfg(unix)]
fn limited(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    let limit = libc::rlimit {
        rlim_cur: FILE_SIZE_LIMIT,
        rlim_max: FILE_SIZE_LIMIT,
    };
    unsafe {
        command.pre_exec(move || {
            let ignored = libc::signal(libc::SIGXFSZ, libc::SIG_IGN) != libc::SIG_ERR;
            if ignored && libc::setrlimit(libc::RLIMIT_FSIZE, &limit) == 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        });
    }
}

#[cfg(unix)]
#[test]
fn a_failed_delivery_after_a_delivered_one_is_reported_at_the_later_print_in_both_engines() {
    delivered_prefix(LATER_FAILURE_CASE, DELIVERED, LATER_PRINT);
}

#[cfg(unix)]
#[test]
fn a_partial_delivery_of_adjacent_writes_blames_the_first_missing_byte_in_both_engines() {
    let case = "r18-handles/undelivered-output-at-first-write";
    delivered_prefix(case, b"a", r#"write(out, "b")"#);
    delivered_prefix(case, b"ab5", r#"print(out, to_string(sum))"#);
}

#[cfg(unix)]
fn delivered_prefix(case: &str, delivered: &[u8], first_missing: &str) {
    let scratch = Scratch::new();
    let (line, col) = place_of(case, first_missing);
    let ending = Ending {
        status: ABORT_STATUS,
        report: Some(Report {
            code: "R0005".to_string(),
            line,
            col,
        }),
    };
    let answer = header(case).setup.stdin;
    let room = usize::try_from(FILE_SIZE_LIMIT).expect("a small limit") - delivered.len();
    for (run, engine) in engines(case, &scratch).iter().enumerate() {
        let (folder, mut command) = launched(engine, case, &scratch, &format!("later-{run}"), &[]);
        let kept = folder.with_extension("stdout");
        let mut filled = vec![b'.'; room];
        let mut stdout = fs::File::create(&kept).expect("an output file");
        stdout
            .write_all(&filled)
            .expect("the offset is just under the limit");
        let (reader, writer) = io::pipe().expect("a pipe");
        command
            .stdin(given(&folder, &answer))
            .stdout(Stdio::from(stdout))
            .stderr(Stdio::from(writer));
        limited(&mut command);
        let seen = ran(command, reader, None);
        held_to(&seen, case, b"", &ending, engine);
        filled.extend(delivered);
        assert_eq!(
            fs::read(&kept).expect("the output file"),
            filled,
            "under {} the delivered prefix is exact",
            engine.name()
        );
    }
}

#[cfg(unix)]
#[test]
fn output_not_open_at_start_is_discarded_in_both_engines() {
    let scratch = Scratch::new();
    let ending = ending(&header(NOT_OPEN_CASE));
    for (run, engine) in engines(NOT_OPEN_CASE, &scratch).iter().enumerate() {
        let (folder, program) = launched(
            engine,
            NOT_OPEN_CASE,
            &scratch,
            &format!("not-open-{run}"),
            &[],
        );
        let mut command = command::colourless(Command::new("sh"));
        command
            .arg("-c")
            .arg("exec \"$@\" >&-")
            .arg("sh")
            .arg(program.get_program())
            .args(program.get_args())
            .current_dir(folder)
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        let (reader, writer) = io::pipe().expect("a pipe");
        command.stderr(Stdio::from(writer));
        let seen = ran(command, reader, None);
        held_to(&seen, NOT_OPEN_CASE, WITH_STDOUT_NOT_OPEN, &ending, engine);
    }
}
