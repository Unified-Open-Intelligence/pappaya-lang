mod clean_runner;
mod command;
mod guide_examples;
mod root;
mod runnable;

use clean_runner::{Clean, outside, spellings};
use guide_examples::*;
use pappaya_cli::conformance::{Workspace, unescape};
use pappaya_english::SourceFile;
use pappaya_fixtures::clutter::LOCAL_CLUTTER;
use pappaya_rust::build::CACHE_VARIABLE;
use pappaya_syntax::{parse, render};
use pulldown_cmark::{Event as Mark, Tag};
use root::repo_root;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

fn pages_in(folder: &Path) -> Result<Vec<(String, String)>, String> {
    guide_examples::pages_in(folder, checkout_ignores_case())
}

const ENGLISH_CASES: &str = "spec/english-conformance";
const SIBLING: &str = "sibling.txt";
const SIBLING_TEXT: &str = "outside the run's folder\n";
const PROPERTIES_VERSION: (u64, u64, u64) = (18, 0, 0);
const REFUSED: i32 = 3;
const CHAPTER_ONE: &str = "crates/pappaya-cli/tests/chapter-one";
const SAID_FILE: &str = "said.pap";

#[derive(Debug, Clone, Copy)]
struct Limits {
    time: Duration,
    output: usize,
    files: usize,
}

const LIMITS: Limits = Limits {
    time: Duration::from_secs(30),
    output: 1 << 20,
    files: 1 << 20,
};

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

fn guide_pages() -> Vec<(String, String)> {
    pages_in(&repo_root().join(GUIDE)).unwrap_or_else(|e| panic!("{e}"))
}

fn shared_cache() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache")
}

fn pappaya() -> Command {
    let mut pappaya = command::pappaya();
    pappaya.env(CACHE_VARIABLE, shared_cache());
    pappaya
}

fn page_name(page: &str) -> &str {
    page.rsplit('/').next().unwrap_or(page)
}

#[derive(Debug, Clone, PartialEq)]
enum Ending {
    Exited(Option<i32>),
    OutOfTime,
    TooMuchOutput,
}

#[derive(Debug)]
struct Ran {
    ending: Ending,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

type Folder = BTreeMap<String, Vec<u8>>;

fn run_words(example: &Example) -> Vec<String> {
    ["run", example.language.file()]
        .iter()
        .map(|word| word.to_string())
        .chain(example.args.iter().flatten().cloned())
        .collect()
}

fn command_words(example: &Example) -> Vec<String> {
    match &example.command {
        Some(words) => words.clone(),
        None => run_words(example),
    }
}

fn run_example(example: &Example, folder: &Path, limits: Limits) -> Result<Ran, String> {
    run_words_in(
        example,
        folder,
        &command_words(example),
        example.stdin.as_deref(),
        limits,
    )
}

fn run_words_in(
    example: &Example,
    folder: &Path,
    words: &[String],
    input: Option<&str>,
    limits: Limits,
) -> Result<Ran, String> {
    place_example(example, folder)?;
    let trace = words
        .first()
        .is_some_and(|word| word == "run")
        .then_some(example);
    run_with_trace(folder, pappaya(), words, input, trace, limits)
}

#[derive(Debug, Clone, Copy)]
enum Reading<'a> {
    Shown(&'a Folder),
    Everything,
    AllBut(&'a str),
}

impl<'a> From<&'a Folder> for Reading<'a> {
    fn from(shown: &'a Folder) -> Self {
        Reading::Shown(shown)
    }
}

impl Reading<'_> {
    fn reads(&self, name: &str) -> bool {
        match self {
            Reading::Shown(shown) => shown.contains_key(name),
            Reading::Everything => true,
            Reading::AllBut(unread) => name != *unread,
        }
    }
}

struct Fresh {
    inside: Workspace,
    outside: Workspace,
}

impl Fresh {
    fn new() -> Result<Fresh, String> {
        let outside = Workspace::create_in(&std::env::temp_dir())?;
        place(outside.folder(), SIBLING, SIBLING_TEXT.as_bytes())?;
        let inside = Workspace::create_in(outside.folder())?;
        Ok(Fresh { inside, outside })
    }

    fn folder(&self) -> &Path {
        self.inside.folder()
    }

    fn untouched(&self) -> Result<(), String> {
        untouched_outside(self.outside.folder(), self.inside.folder())
    }
}

fn in_fresh_folder<'a>(
    reading: impl Into<Reading<'a>>,
    limits: Limits,
    run: impl FnOnce(&Path) -> Result<Ran, String>,
) -> Result<(Ran, Folder), String> {
    let fresh = Fresh::new()?;
    let ran = run(fresh.folder())?;
    let left = left_in(fresh.folder(), reading, limits.files)?;
    fresh.untouched()?;
    Ok((ran, left))
}

fn untouched_outside(outside: &Path, inside: &Path) -> Result<(), String> {
    for entry in
        fs::read_dir(outside).map_err(|e| format!("cannot list the folder around the run: {e}"))?
    {
        let entry_path = entry
            .map_err(|e| format!("cannot list the folder around the run: {e}"))?
            .path();
        if entry_path != inside && entry_path != outside.join(SIBLING) {
            return Err(format!(
                "the program made `{}` outside its folder",
                entry_path.file_name().unwrap_or_default().to_string_lossy()
            ));
        }
    }
    let sibling = fs::symlink_metadata(outside.join(SIBLING))
        .map_err(|e| format!("the program removed `{SIBLING}` outside its folder: {e}"))?;
    let mut budget = SIBLING_TEXT.len();
    let text = sibling
        .is_file()
        .then(|| {
            read_wanted(
                &outside.join(SIBLING),
                SIBLING,
                true,
                &mut budget,
                SIBLING_TEXT.len(),
            )
            .ok()
        })
        .flatten();
    match text {
        Some(text) if text == SIBLING_TEXT.as_bytes() => Ok(()),
        _ => Err(format!(
            "the program changed `{SIBLING}` outside its folder"
        )),
    }
}

fn place(folder: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(folder.join(name))
        .map_err(|e| format!("cannot place `{name}` in the run's folder: {e}"))?;
    file.write_all(bytes)
        .map_err(|e| format!("cannot write `{name}`: {e}"))
}

fn place_example(example: &Example, folder: &Path) -> Result<(), String> {
    place(folder, example.language.file(), example.program.as_bytes())?;
    example
        .files
        .iter()
        .try_for_each(|(name, text)| place(folder, name, text.as_bytes()))
}

struct PromptStream {
    expected: Vec<u8>,
    matched: mpsc::Sender<usize>,
}

fn prompt_stream(expected: &str) -> (PromptStream, Receiver<usize>) {
    let (matched, progress) = mpsc::channel();
    let stream = PromptStream {
        expected: expected.as_bytes().to_vec(),
        matched,
    };
    (stream, progress)
}

fn wait_for_prompt(
    stream: &str,
    progress: &Receiver<usize>,
    seen: &mut usize,
    needed: usize,
    deadline: Instant,
) -> std::io::Result<()> {
    while *seen < needed {
        *seen = progress
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|e| std::io::Error::other(format!(
                "waiting for the trace on {stream} before answering ({seen} of {needed} bytes): {e}"
            )))?;
    }
    Ok(())
}

fn run_in(
    folder: &Path,
    program: Command,
    words: &[String],
    input: Option<&str>,
    limits: Limits,
) -> Result<Ran, String> {
    run_with_trace(folder, program, words, input, None, limits)
}

fn run_with_trace(
    folder: &Path,
    mut program: Command,
    words: &[String],
    input: Option<&str>,
    trace: Option<&Example>,
    limits: Limits,
) -> Result<Ran, String> {
    let shown = Path::new(program.get_program()).display().to_string();
    let mut child = program
        .current_dir(folder)
        .args(words)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{shown} does not start: {e}"))?;
    let mut stdin = child.stdin.take().expect("a pipe to standard input");
    let started = Instant::now();
    let deadline = started + limits.time;
    let (writer, output_trace, error_trace) = if let Some(example) =
        trace.filter(|e| !e.trace.is_empty())
    {
        let (output_trace, stdout) = prompt_stream(example.stdout.as_deref().unwrap_or_default());
        let (error_trace, stderr) = prompt_stream(example.stderr.as_deref().unwrap_or_default());
        let answers = example.trace.clone();
        let writer = in_background(move || {
            let mut out = 0;
            let mut err = 0;
            for answer in answers {
                wait_for_prompt("stdout", &stdout, &mut out, answer.stdout_before, deadline)?;
                wait_for_prompt("stderr", &stderr, &mut err, answer.stderr_before, deadline)?;
                stdin.write_all(answer.line.as_bytes())?;
            }
            Ok(())
        });
        (writer, Some(output_trace), Some(error_trace))
    } else {
        let input = input.unwrap_or_default().to_string();
        let writer = in_background(move || match stdin.write_all(input.as_bytes()) {
            Err(e) if e.kind() == ErrorKind::BrokenPipe => Ok(()),
            written => written,
        });
        (writer, None, None)
    };
    let overflowed = Arc::new(AtomicBool::new(false));
    let stdout = read_in_background(
        child.stdout.take().expect("a pipe from standard output"),
        limits.output,
        Arc::clone(&overflowed),
        output_trace,
    );
    let stderr = read_in_background(
        child.stderr.take().expect("a pipe from standard error"),
        limits.output,
        Arc::clone(&overflowed),
        error_trace,
    );
    let ending = loop {
        if let Some(status) = child.try_wait().map_err(|e| format!("cannot wait: {e}"))? {
            break Ending::Exited(status.code());
        }
        let over = overflowed.load(Ordering::SeqCst);
        if over || started.elapsed() > limits.time {
            child
                .kill()
                .map_err(|e| format!("cannot stop {shown}: {e}"))?;
            child.wait().map_err(|e| format!("cannot wait: {e}"))?;
            break if over {
                Ending::TooMuchOutput
            } else {
                Ending::OutOfTime
            };
        }
        thread::sleep(Duration::from_millis(5));
    };
    let deadline = Instant::now() + limits.time;
    awaited(writer, deadline, "standard input")?;
    let stdout = awaited(stdout, deadline, "standard output")?;
    let stderr = awaited(stderr, deadline, "standard error")?;
    let ending = if overflowed.load(Ordering::SeqCst) {
        Ending::TooMuchOutput
    } else {
        ending
    };
    Ok(Ran {
        ending,
        stdout,
        stderr,
    })
}

fn in_background<T: Send + 'static>(
    work: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> Receiver<std::io::Result<T>> {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || send.send(work()));
    receive
}

fn read_in_background(
    source: impl Read + Send + 'static,
    limit: usize,
    overflowed: Arc<AtomicBool>,
    trace: Option<PromptStream>,
) -> Receiver<std::io::Result<Vec<u8>>> {
    in_background(move || read_capped(source, limit, &overflowed, trace))
}

fn read_capped(
    mut source: impl Read,
    limit: usize,
    overflowed: &AtomicBool,
    trace: Option<PromptStream>,
) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match source.read(&mut chunk) {
            Ok(0) => return Ok(bytes),
            Ok(read) => {
                bytes.extend_from_slice(&chunk[..read]);
                if bytes.len() > limit {
                    bytes.truncate(limit);
                    if let Err(cut) = std::str::from_utf8(&bytes)
                        && cut.error_len().is_none()
                    {
                        bytes.truncate(cut.valid_up_to());
                    }
                    overflowed.store(true, Ordering::SeqCst);
                    return Ok(bytes);
                }
                if let Some(trace) = &trace {
                    let start = bytes.len() - read;
                    if trace.expected.get(start..bytes.len()) != Some(&chunk[..read]) {
                        return Err(std::io::Error::other(format!(
                            "output differs from the trace after byte {start}"
                        )));
                    }
                    if chunk[..read].contains(&b'\n') {
                        let _ = trace.matched.send(bytes.len());
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

fn awaited<T>(
    receiver: Receiver<std::io::Result<T>>,
    deadline: Instant,
    stream: &str,
) -> Result<T, String> {
    match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(e)) => Err(format!("cannot use the program's {stream}: {e}")),
        Err(RecvTimeoutError::Timeout) => Err(format!(
            "the program's {stream} was still open when the time limit ran out after it ended"
        )),
        Err(RecvTimeoutError::Disconnected) => {
            Err(format!("the {stream} worker stopped without an answer"))
        }
    }
}

fn left_in<'a>(
    folder: &Path,
    reading: impl Into<Reading<'a>>,
    budget: usize,
) -> Result<Folder, String> {
    let reading = reading.into();
    let mut found = Folder::new();
    let mut left_to_read = budget;
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(dir) = waiting.pop() {
        let entries = fs::read_dir(&dir).map_err(|e| format!("cannot list the folder: {e}"))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("cannot list the folder: {e}"))?;
            let entry_path = entry.path();
            let name = entry_path
                .strip_prefix(folder)
                .map_err(|e| format!("a file outside the folder: {e}"))?
                .to_string_lossy()
                .replace('\\', "/");
            let kind = entry
                .file_type()
                .map_err(|e| format!("cannot read {name}: {e}"))?;
            if kind.is_dir() {
                found.insert(format!("{name}/"), Vec::new());
                waiting.push(entry_path);
            } else {
                let bytes = if reading.reads(&name) {
                    read_wanted(
                        &entry_path,
                        &name,
                        kind.is_file(),
                        &mut left_to_read,
                        budget,
                    )?
                } else {
                    Vec::new()
                };
                found.insert(name, bytes);
            }
        }
    }
    Ok(found)
}

fn read_wanted(
    path: &Path,
    name: &str,
    plain_file: bool,
    left_to_read: &mut usize,
    budget: usize,
) -> Result<Vec<u8>, String> {
    if !plain_file {
        return Err(format!("`{name}` is not a plain file"));
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(*left_to_read as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("cannot read {name}: {e}"))?;
    *left_to_read = left_to_read
        .checked_sub(bytes.len())
        .ok_or_else(|| format!("the files the test reads hold more than {budget} bytes"))?;
    Ok(bytes)
}

fn program_folder(example: &Example) -> Folder {
    Folder::from([(
        example.language.file().to_string(),
        example.program.clone().into_bytes(),
    )])
}

fn given_folder(example: &Example) -> Folder {
    let mut given = program_folder(example);
    for (name, text) in &example.files {
        given.insert(name.clone(), text.clone().into_bytes());
    }
    given
}

fn expected_folder(example: &Example) -> Folder {
    let mut wanted = given_folder(example);
    for (name, text) in &example.afterwards {
        wanted.insert(name.clone(), text.clone().into_bytes());
    }
    wanted
}

#[derive(Debug, Clone)]
enum Said {
    Blocks(BTreeMap<String, String>),
    Step(String),
}

impl Said {
    fn of(&self, key: &str) -> String {
        match self {
            Said::Blocks(blocks) => match blocks.get(key) {
                Some(at) => format!("the ```{key} block at {at}"),
                None if matches!(key, "stdout" | "stderr") && blocks.contains_key("trace") => {
                    format!("the ```trace block at {}", blocks["trace"])
                }
                None => format!("the guide, with no ```{key} block,"),
            },
            Said::Step(step) => step.clone(),
        }
    }

    fn of_file(&self, name: &str) -> String {
        match self {
            Said::Blocks(blocks) => ["file-after", "file"]
                .iter()
                .map(|kind| format!("{kind} {name}"))
                .find(|key| blocks.contains_key(key))
                .map_or_else(|| "the guide".to_string(), |key| self.of(&key)),
            Said::Step(step) => step.clone(),
        }
    }
}

#[derive(Debug, Clone)]
struct Wanted {
    status: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    folder: Folder,
    said: Said,
}

fn wanted_of(example: &Example) -> Wanted {
    Wanted {
        status: example.status,
        stdout: example.stdout.clone().unwrap_or_default().into_bytes(),
        stderr: example.stderr.clone().unwrap_or_default().into_bytes(),
        folder: expected_folder(example),
        said: Said::Blocks(example.blocks.clone()),
    }
}

fn quiet(status: i32, folder: Folder, said: &str) -> Wanted {
    Wanted {
        status: Some(status),
        stdout: Vec::new(),
        stderr: Vec::new(),
        folder,
        said: Said::Step(said.to_string()),
    }
}

fn agreeing_with(step: &str, (ran, left): &(Ran, Folder)) -> Wanted {
    Wanted {
        status: match ran.ending {
            Ending::Exited(status) => status,
            _ => None,
        },
        stdout: ran.stdout.clone(),
        stderr: ran.stderr.clone(),
        folder: left.clone(),
        said: Said::Step(format!("`{step}`")),
    }
}

fn shown(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => format!("{bytes:?} (not UTF-8)\n"),
    }
}

fn mismatches(example: &Example, ran: &Ran, left: &Folder, limits: Limits) -> Vec<String> {
    differences(&wanted_of(example), ran, left, limits)
}

fn differences(want: &Wanted, ran: &Ran, left: &Folder, limits: Limits) -> Vec<String> {
    let mut problems = Vec::new();
    let status = match ran.ending {
        Ending::Exited(status) => status,
        Ending::OutOfTime => {
            problems.push(format!(
                "the program did not finish within {:?} and was stopped",
                limits.time
            ));
            None
        }
        Ending::TooMuchOutput => {
            problems.push(format!(
                "the program wrote more than {} bytes to a stream and was stopped",
                limits.output
            ));
            None
        }
    };
    if status != want.status {
        problems.push(format!(
            "exit status: {} says {:?}, the program gave {status:?}",
            want.said.of("status"),
            want.status
        ));
    }
    let streams = [
        ("standard output", "stdout", &want.stdout, &ran.stdout),
        ("standard error", "stderr", &want.stderr, &ran.stderr),
    ];
    for (stream, key, want_bytes, got) in streams {
        if want_bytes != got {
            problems.push(format!(
                "{stream}: {} says\n{}--- the program gave\n{}---",
                want.said.of(key),
                shown(want_bytes),
                shown(got)
            ));
        }
    }
    let names: BTreeSet<&String> = want.folder.keys().chain(left.keys()).collect();
    for name in names {
        match (want.folder.get(name), left.get(name)) {
            (Some(wanted), Some(got)) if wanted != got => problems.push(format!(
                "file {name}: {} says\n{}--- the program left\n{}---",
                want.said.of_file(name),
                shown(wanted),
                shown(got)
            )),
            (Some(_), None) => problems.push(format!(
                "file {name}: {} says it is there afterwards, and the program left none",
                want.said.of_file(name)
            )),
            (None, Some(_)) => problems.push(format!(
                "file {name}: the program left it, and {} does not show it",
                want.said.of_file(name)
            )),
            _ => {}
        }
    }
    problems
}

fn run_problems(example: &Example, limits: Limits) -> Vec<String> {
    match example.language {
        Language::Strict => strict_problems(example, limits),
        Language::English => english_gate(example, limits),
    }
}

type Outcome = Result<(Ran, Folder), String>;

fn step_problems(
    example: &Example,
    step: &str,
    wanted: Option<&Wanted>,
    outcome: &Outcome,
    limits: Limits,
) -> Vec<String> {
    let found = match (outcome, wanted) {
        (Ok((ran, left)), Some(wanted)) => differences(wanted, ran, left, limits),
        (Ok(_), None) => Vec::new(),
        (Err(problem), _) => vec![problem.clone()],
    };
    found
        .into_iter()
        .map(|problem| format!("{} ({step}): {problem}", example.location))
        .collect()
}

fn pappaya_step(
    example: &Example,
    words: &[String],
    input: Option<&str>,
    reading: Reading,
    limits: Limits,
) -> Outcome {
    in_fresh_folder(reading, limits, |folder| {
        run_words_in(example, folder, words, input, limits)
    })
}

fn words_of(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

fn written_or(example: &Example, verb: &str) -> Vec<String> {
    match &example.command {
        Some(words) if words[0] == verb => words.clone(),
        _ => words_of(&[verb, ENGLISH_FILE]),
    }
}

fn binary_name(build: &[String]) -> String {
    match build {
        [_, _, flag, name] if flag == "-o" => name.clone(),
        _ => format!("example{}", std::env::consts::EXE_SUFFIX),
    }
}

fn step_name(first: &str, words: &[String]) -> String {
    std::iter::once(first)
        .chain(words.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

fn with_binary(mut folder: Folder, binary: &str) -> Folder {
    folder.insert(binary.to_string(), Vec::new());
    folder
}

struct Built {
    build: (Ran, Folder),
    binary: Option<Outcome>,
    clean: Option<Outcome>,
}

fn hands_on_its_binary(example: &Example) -> bool {
    cfg!(unix)
        && !refused(example)
        && example
            .command
            .as_ref()
            .is_some_and(|words| words[0] == "build")
}

fn clean_step(
    example: &Example,
    built: &Path,
    binary: &str,
    after: Reading,
    limits: Limits,
) -> Outcome {
    let checkout = spellings(&repo_root())?;
    let clean = Clean::new(&outside(&checkout[1])?, None)?;
    let problems = clean.problems(&checkout);
    if !problems.is_empty() {
        return Err(problems.join("; "));
    }
    let folder = clean.folder.folder();
    runnable::copy(built, &folder.join(binary))
        .map_err(|e| format!("cannot copy `{binary}` into the clean folder: {e}"))?;
    example
        .files
        .iter()
        .try_for_each(|(name, text)| place(folder, name, text.as_bytes()))?;
    let program = clean.command(format!("./{binary}"));
    let args = example.args.as_deref().unwrap_or(&[]);
    let ran = run_with_trace(
        folder,
        program,
        args,
        example.stdin.as_deref(),
        Some(example),
        limits,
    )?;
    let left = left_in(folder, after, limits.files)?;
    Ok((ran, left))
}

fn launchable(example: &Example, folder: &Path, binary: &str, left: &Folder) -> Result<(), String> {
    let given = given_folder(example);
    let new: Vec<&str> = left
        .keys()
        .filter(|name| !given.contains_key(*name))
        .map(String::as_str)
        .collect();
    if new != [binary] {
        return Err(format!(
            "the build left {new:?} beside its inputs, not only `{binary}`, so nothing is run"
        ));
    }
    if let Some((name, _)) = given
        .iter()
        .find(|(name, bytes)| left.get(*name) != Some(*bytes))
    {
        return Err(format!(
            "the build changed or removed `{name}`, so nothing is run"
        ));
    }
    let kind = fs::symlink_metadata(folder.join(binary))
        .map_err(|e| format!("cannot look at `{binary}`: {e}"))?
        .file_type();
    match kind.is_file() {
        true => Ok(()),
        false => Err(format!(
            "`{binary}` is not a regular file, so it is not run"
        )),
    }
}

fn build_step(
    example: &Example,
    words: &[String],
    binary: &str,
    after: Reading,
    limits: Limits,
) -> Result<Built, String> {
    let fresh = Fresh::new()?;
    let folder = fresh.folder();
    place_example(example, folder)?;
    let built = run_in(folder, pappaya(), words, None, limits)?;
    let left = left_in(folder, &given_folder(example), limits.files)?;
    fresh.untouched()?;
    let binary_run = (built.ending == Ending::Exited(Some(0))).then(|| {
        launchable(example, folder, binary, &left)?;
        let program = command::colourless(Command::new(folder.join(binary)));
        let args = example.args.as_deref().unwrap_or(&[]);
        let ran = run_with_trace(
            folder,
            program,
            args,
            example.stdin.as_deref(),
            Some(example),
            limits,
        )?;
        let after_run = left_in(folder, after, limits.files)?;
        fresh.untouched()?;
        Ok((ran, after_run))
    });
    let clean_run = (hands_on_its_binary(example) && matches!(binary_run, Some(Ok(_))))
        .then(|| clean_step(example, &folder.join(binary), binary, after, limits));
    Ok(Built {
        build: (built, left),
        binary: binary_run,
        clean: clean_run,
    })
}

fn refusing(outcome: &(Ran, Folder), blocks: &Wanted) -> Wanted {
    Wanted {
        status: Some(REFUSED),
        said: blocks.said.clone(),
        ..agreeing_with("", outcome)
    }
}

fn refused(example: &Example) -> bool {
    example.status == Some(REFUSED)
}

fn json_check(example: &Example) -> bool {
    checks_only(example)
        && example
            .command
            .as_ref()
            .is_some_and(|words| words.len() == 3)
}

fn described(example: &Example) -> bool {
    !shows_no_run(example) || (refused(example) && !json_check(example))
}

fn plain_check() -> Vec<String> {
    words_of(&["check", ENGLISH_FILE])
}

fn reading_of<'a>(example: &Example, blocks: &'a Wanted) -> Reading<'a> {
    match described(example) {
        true => Reading::Shown(&blocks.folder),
        false => Reading::Everything,
    }
}

fn after_of<'a>(example: &Example, reference: &'a Wanted, binary: &'a str) -> Reading<'a> {
    match described(example) {
        true => Reading::Shown(&reference.folder),
        false => Reading::AllBut(binary),
    }
}

fn check_wanted_of(example: &Example, blocks: &Wanted, checked: &Outcome) -> Option<Wanted> {
    match (checks_only(example), json_check(example), refused(example)) {
        (true, false, _) | (false, _, true) => Some(blocks.clone()),
        (true, true, true) => checked
            .as_ref()
            .ok()
            .map(|outcome| refusing(outcome, blocks)),
        _ => Some(quiet(0, given_folder(example), "a passing `pappaya check`")),
    }
}

fn reference_of(
    example: &Example,
    blocks: &Wanted,
    checked: &Outcome,
    ran: &Outcome,
) -> Option<Wanted> {
    let plain = step_name("pappaya", &plain_check());
    let run = step_name("pappaya", &run_words(example));
    match (described(example), refused(example)) {
        (true, _) => Some(blocks.clone()),
        (false, true) => checked
            .as_ref()
            .ok()
            .map(|outcome| agreeing_with(&plain, outcome)),
        (false, false) => ran
            .as_ref()
            .ok()
            .map(|outcome| agreeing_with(&run, outcome)),
    }
}

fn json_problems(example: &Example, blocks: &Wanted, limits: Limits) -> Vec<String> {
    let Some(words) = example.command.clone().filter(|_| json_check(example)) else {
        return Vec::new();
    };
    let reported = pappaya_step(example, &words, None, (&blocks.folder).into(), limits);
    step_problems(
        example,
        &step_name("pappaya", &words),
        Some(blocks),
        &reported,
        limits,
    )
}

fn run_held_to(
    example: &Example,
    reference: &Wanted,
    ran: &Outcome,
    limits: Limits,
) -> Vec<String> {
    let step = step_name("pappaya", &run_words(example));
    let wanted = (described(example) || refused(example)).then_some(reference);
    step_problems(example, &step, wanted, ran, limits)
}

fn build_held_to(
    example: &Example,
    reference: &Wanted,
    build_words: &[String],
    built: &Outcome,
    limits: Limits,
) -> Vec<String> {
    let binary = binary_name(build_words);
    let wanted = match refused(example) {
        true => Wanted {
            folder: given_folder(example),
            ..reference.clone()
        },
        false => quiet(
            0,
            with_binary(given_folder(example), &binary),
            "a successful `pappaya build`",
        ),
    };
    let step = step_name("pappaya", build_words);
    step_problems(example, &step, Some(&wanted), built, limits)
}

fn binary_held_to(
    example: &Example,
    reference: &Wanted,
    binary: &str,
    outcome: &Outcome,
    limits: Limits,
) -> Vec<String> {
    let wanted = Wanted {
        folder: with_binary(reference.folder.clone(), binary),
        ..reference.clone()
    };
    let args = example.args.as_deref().unwrap_or(&[]);
    let step = step_name(&format!("./{binary}"), args);
    step_problems(example, &step, Some(&wanted), outcome, limits)
}

fn clean_held_to(
    example: &Example,
    reference: &Wanted,
    binary: &str,
    outcome: &Outcome,
    limits: Limits,
) -> Vec<String> {
    let mut folder = with_binary(reference.folder.clone(), binary);
    folder.remove(example.language.file());
    let wanted = Wanted {
        folder,
        ..reference.clone()
    };
    let args = example.args.as_deref().unwrap_or(&[]);
    let step = step_name(&format!("env -i ./{binary}"), args);
    step_problems(example, &step, Some(&wanted), outcome, limits)
}

fn english_gate(example: &Example, limits: Limits) -> Vec<String> {
    let blocks = wanted_of(example);
    let reading = reading_of(example, &blocks);
    let plain = plain_check();
    let checked = pappaya_step(example, &plain, None, reading, limits);
    let check_wanted = check_wanted_of(example, &blocks, &checked);
    let plain_step = step_name("pappaya", &plain);
    let mut problems = step_problems(
        example,
        &plain_step,
        check_wanted.as_ref(),
        &checked,
        limits,
    );
    problems.extend(json_problems(example, &blocks, limits));
    let run_words = run_words(example);
    let ran = pappaya_step(
        example,
        &run_words,
        example.stdin.as_deref(),
        reading,
        limits,
    );
    let Some(reference) = reference_of(example, &blocks, &checked, &ran) else {
        let run_step = step_name("pappaya", &run_words);
        return [
            problems,
            step_problems(example, &run_step, None, &ran, limits),
        ]
        .concat();
    };
    problems.extend(run_held_to(example, &reference, &ran, limits));
    problems.extend(explain_held_to(
        example, &blocks, &reference, reading, limits,
    ));
    let build_words = written_or(example, "build");
    let binary = binary_name(&build_words);
    let after = after_of(example, &reference, &binary);
    let built = match build_step(example, &build_words, &binary, after, limits) {
        Ok(built) => built,
        Err(problem) => {
            let build_step = step_name("pappaya", &build_words);
            problems.push(format!("{} ({build_step}): {problem}", example.location));
            return problems;
        }
    };
    problems.extend(build_held_to(
        example,
        &reference,
        &build_words,
        &Ok(built.build),
        limits,
    ));
    if let (false, Some(outcome)) = (refused(example), &built.binary) {
        problems.extend(binary_held_to(
            example, &reference, &binary, outcome, limits,
        ));
    }
    if let Some(outcome) = &built.clean {
        problems.extend(clean_held_to(example, &reference, &binary, outcome, limits));
    }
    problems
}

fn explain_held_to(
    example: &Example,
    blocks: &Wanted,
    reference: &Wanted,
    reading: Reading,
    limits: Limits,
) -> Vec<String> {
    let words = words_of(&["explain", ENGLISH_FILE]);
    let step = step_name("pappaya", &words);
    let explained = pappaya_step(example, &words, None, reading, limits);
    if refused(example) {
        return step_problems(example, &step, Some(reference), &explained, limits);
    }
    let said = match &explained {
        Ok((ran, _)) => ran.stdout.clone(),
        Err(_) => Vec::new(),
    };
    let mut problems: Vec<String> = explain_wanted(example, blocks, &said)
        .iter()
        .flat_map(|wanted| step_problems(example, &step, Some(wanted), &explained, limits))
        .collect();
    problems.dedup();
    match problems.is_empty() {
        true => said_back_problems(example, &said, limits),
        false => problems,
    }
}

fn explain_wanted(example: &Example, blocks: &Wanted, said: &[u8]) -> Vec<Wanted> {
    let passing = Wanted {
        stdout: said.to_vec(),
        ..quiet(0, given_folder(example), "a passing `pappaya explain`")
    };
    match explains(example) {
        true => vec![passing, blocks.clone()],
        false => vec![passing],
    }
}

fn said_back_problems(example: &Example, said: &[u8], limits: Limits) -> Vec<String> {
    let step = step_name("pappaya", &words_of(&["explain", ENGLISH_FILE]));
    let Ok(said) = std::str::from_utf8(said) else {
        return vec![format!(
            "{} ({step}): its say-back is not UTF-8",
            example.location
        )];
    };
    let saved = Folder::from([(SAID_FILE.to_string(), said.as_bytes().to_vec())]);
    let check_words = words_of(&["check", SAID_FILE]);
    let checked = in_fresh_folder(&saved, limits, |folder| {
        place(folder, SAID_FILE, said.as_bytes())?;
        run_in(folder, pappaya(), &check_words, None, limits)
    });
    let wanted = quiet(
        0,
        saved.clone(),
        "a passing `pappaya check` of the say-back",
    );
    let mut problems = step_problems(
        example,
        &step_name("pappaya", &check_words),
        Some(&wanted),
        &checked,
        limits,
    );
    problems.extend(
        other_strict_code(example, said)
            .map(|problem| format!("{} ({step}): {problem}", example.location)),
    );
    problems
}

fn other_strict_code(example: &Example, said: &str) -> Option<String> {
    let mapped = |name: &str, text: &str| {
        pappaya_english::read(&[SourceFile {
            name: name.to_string(),
            text: text.to_string(),
        }])
        .map(|program| pappaya_english::canonical(&program))
    };
    match (
        mapped(ENGLISH_FILE, &example.program),
        mapped(SAID_FILE, said),
    ) {
        (Ok(written), Ok(back)) if written == back => None,
        (Ok(_), Ok(_)) => Some("its say-back maps to other strict code than the example".into()),
        (Err(refusal), _) => Some(format!("the example does not read: {refusal}")),
        (_, Err(refusal)) => Some(format!("its say-back does not read: {refusal}")),
    }
}

fn strict_problems(example: &Example, limits: Limits) -> Vec<String> {
    let found = match in_fresh_folder(&expected_folder(example), limits, |folder| {
        run_example(example, folder, limits)
    }) {
        Ok((ran, left)) => mismatches(example, &ran, &left, limits),
        Err(problem) => vec![problem],
    };
    let command = format!("pappaya {}", command_words(example).join(" "));
    found
        .into_iter()
        .map(|problem| format!("{} ({command}): {problem}", example.location))
        .collect()
}

#[test]
fn every_guide_example_runs_as_written() {
    let failures: Vec<String> = all_examples()
        .iter()
        .flat_map(|example| run_problems(example, LIMITS))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn a_page_whose_program_never_ends_is_stopped_in_time() {
    let page = "```papx\nfunction main() {\n    while true {\n    }\n}\n```\n```status\n2\n```\n";
    let found = examples("page", page).expect("a well-formed page");
    let limits = Limits {
        time: Duration::from_millis(300),
        ..LIMITS
    };
    let started = Instant::now();
    let problems = run_problems(&found[0], limits);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(
        problems
            .iter()
            .filter(|p| p.contains("did not finish"))
            .count(),
        1,
        "{problems:?}"
    );
}

fn program_only(program: &str) -> Example {
    Example {
        location: "a test".to_string(),
        program: program.to_string(),
        status: Some(0),
        ..Example::default()
    }
}

fn run_alone(example: &Example, limits: Limits) -> (Ran, Folder) {
    in_fresh_folder(&expected_folder(example), limits, |folder| {
        run_example(example, folder, limits)
    })
    .expect("a run")
}

#[test]
fn a_run_past_its_time_is_stopped_and_reported() {
    let example = program_only("function main() {\n    while true {\n    }\n}\n");
    let limits = Limits {
        time: Duration::from_millis(300),
        ..LIMITS
    };
    let (ran, left) = run_alone(&example, limits);
    assert_eq!(ran.ending, Ending::OutOfTime);
    let problems = mismatches(&example, &ran, &left, limits);
    assert!(
        problems.iter().any(|p| p.contains("did not finish")),
        "{problems:?}"
    );
}

#[test]
fn a_run_that_writes_without_end_is_stopped_and_reported_on_either_stream() {
    let limits = Limits {
        output: 4096,
        ..LIMITS
    };
    for handle in ["out: Stdout", "err: Stderr"] {
        let name = &handle[..3];
        let example = program_only(&format!(
            "function main({handle}) {{\n    while true {{\n        print({name}, \"again\");\n    }}\n}}\n"
        ));
        let (ran, left) = run_alone(&example, limits);
        assert_eq!(ran.ending, Ending::TooMuchOutput, "{handle}");
        assert!(ran.stdout.len() <= limits.output && ran.stderr.len() <= limits.output);
        assert!(ran.stdout.len() + ran.stderr.len() > 0, "{handle}");
        let problems = mismatches(&example, &ran, &left, limits);
        assert!(
            problems.iter().any(|p| p.contains("more than 4096 bytes")),
            "{problems:?}"
        );
    }
}

#[test]
fn a_stream_is_cut_on_a_character_boundary() {
    let flag = AtomicBool::new(false);
    let bytes = read_capped("aaa\u{20ac}".as_bytes(), 4, &flag, None).expect("bytes");
    assert_eq!(bytes, b"aaa");
    assert!(flag.load(Ordering::SeqCst));
    let flag = AtomicBool::new(false);
    let whole = read_capped("aaa\u{20ac}".as_bytes(), 6, &flag, None).expect("bytes");
    assert_eq!(whole, "aaa\u{20ac}".as_bytes());
    assert!(!flag.load(Ordering::SeqCst));
}

struct Broken;

impl Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("the pipe broke"))
    }
}

#[test]
fn a_stream_that_cannot_be_read_is_reported() {
    let reader = read_in_background(
        Broken,
        LIMITS.output,
        Arc::new(AtomicBool::new(false)),
        None,
    );
    let problem =
        awaited(reader, Instant::now() + LIMITS.time, "standard output").expect_err("a read error");
    assert!(
        problem.contains("cannot use the program's standard output: the pipe broke"),
        "{problem}"
    );
}

#[cfg(unix)]
#[test]
fn a_stream_left_open_after_the_program_ends_is_reported_in_time() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    let limits = Limits {
        time: Duration::from_millis(300),
        ..LIMITS
    };
    let started = Instant::now();
    let words = ["-c".to_string(), "sleep 3 &".to_string()];
    let problem = run_in(
        workspace.folder(),
        Command::new("/bin/sh"),
        &words,
        None,
        limits,
    )
    .expect_err("a stream held open by a child of the program");
    assert!(problem.contains("still open"), "{problem}");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn every_file_a_run_leaves_is_compared_byte_for_byte() {
    let writes = "function main(fs: Fs) -> Result[Unit, IoError] {\n    write_file(fs, \"extra.txt\", \"x\")?;\n    write_file(fs, \"given.txt\", \"changed\")?;\n    write_file(fs, \"example\", \"a binary's name\")?;\n    return Ok(());\n}\n";
    let mut example = program_only(writes);
    example.files = vec![("given.txt".to_string(), "kept\n".to_string())];
    let (ran, left) = run_alone(&example, LIMITS);
    let problems = mismatches(&example, &ran, &left, LIMITS);
    for name in ["extra.txt", "example"] {
        assert!(
            problems
                .iter()
                .any(|p| p.starts_with(&format!("file {name}: the program left it"))),
            "{problems:?}"
        );
    }
    assert!(
        problems.iter().any(|p| p.starts_with("file given.txt:")),
        "{problems:?}"
    );
    example.afterwards = vec![
        ("example".to_string(), "a binary's name".to_string()),
        ("extra.txt".to_string(), "x".to_string()),
        ("given.txt".to_string(), "changed".to_string()),
    ];
    let (ran, left) = run_alone(&example, LIMITS);
    assert_eq!(
        mismatches(&example, &ran, &left, LIMITS),
        Vec::<String>::new()
    );
    let problems = mismatches(&example, &ran, &Folder::new(), LIMITS);
    assert_eq!(problems.len(), 4, "{problems:?}");
    let mut malformed = left.clone();
    malformed.insert("extra.txt".to_string(), vec![0xff]);
    example.afterwards[1].1 = "\u{fffd}".to_string();
    let problems = mismatches(&example, &ran, &malformed, LIMITS);
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("file extra.txt:") && p.contains("not UTF-8")),
        "{problems:?}"
    );
    let mut ran = ran;
    ran.stdout = vec![0xff];
    example.stdout = Some("\u{fffd}".to_string());
    let problems = mismatches(&example, &ran, &left, LIMITS);
    assert!(
        problems.iter().any(|p| p.starts_with("standard output:")),
        "{problems:?}"
    );
}

#[test]
fn a_run_that_reaches_outside_its_folder_is_reported() {
    let cases = [
        (
            "write_file(fs, \"../stray.txt\", \"x\")?;",
            "made `stray.txt` outside",
        ),
        (
            "write_file(fs, \"../sibling.txt\", \"x\")?;",
            "changed `sibling.txt` outside",
        ),
    ];
    for (write, why) in cases {
        let example = program_only(&format!(
            "function main(fs: Fs) -> Result[Unit, IoError] {{\n    {write}\n    return Ok(());\n}}\n"
        ));
        let problem = in_fresh_folder(&expected_folder(&example), LIMITS, |folder| {
            run_example(&example, folder, LIMITS)
        })
        .expect_err("a write outside the folder");
        assert!(problem.contains(why), "{problem}");
    }
}

#[test]
fn a_file_the_guide_does_not_show_is_named_and_never_read() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    let folder = workspace.folder();
    fs::write(folder.join("big.txt"), vec![b'x'; 4096]).expect("a big file");
    fs::write(folder.join(PROGRAM_FILE), "P\n").expect("the program");
    let wanted = expected_folder(&program_only("P\n"));
    let left = left_in(folder, &wanted, 1024).expect("the folder");
    assert_eq!(
        left,
        Folder::from([
            ("big.txt".to_string(), Vec::new()),
            (PROGRAM_FILE.to_string(), b"P\n".to_vec()),
        ])
    );
    let problems = mismatches(&program_only("P\n"), &exited_cleanly(), &left, LIMITS);
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("file big.txt: the program left it")),
        "{problems:?}"
    );
}

#[test]
fn the_files_the_guide_shows_are_read_only_up_to_a_limit() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    let folder = workspace.folder();
    fs::write(folder.join("big.txt"), vec![b'x'; 4096]).expect("a big file");
    let mut example = program_only("P\n");
    example.afterwards = vec![("big.txt".to_string(), "x".repeat(4096))];
    let wanted = expected_folder(&example);
    let refused = left_in(folder, &wanted, 1024).expect_err("past the limit");
    assert!(refused.contains("more than 1024 bytes"), "{refused}");
    let left = left_in(folder, &wanted, 8192).expect("within the limit");
    assert_eq!(left["big.txt"].len(), 4096);
}

#[cfg(unix)]
#[test]
fn a_file_the_guide_shows_must_be_a_plain_file() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    let folder = workspace.folder();
    std::os::unix::fs::symlink("/dev/zero", folder.join("link.txt")).expect("a link");
    let mut example = program_only("P\n");
    example.afterwards = vec![("link.txt".to_string(), String::new())];
    let refused = left_in(folder, &expected_folder(&example), LIMITS.files).expect_err("a link");
    assert!(refused.contains("not a plain file"), "{refused}");
}

#[test]
fn every_folder_a_run_leaves_is_listed() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    let folder = workspace.folder();
    fs::create_dir_all(folder.join("target/debug")).expect("a folder");
    fs::write(folder.join("target/debug/example"), "P\n").expect("a file");
    fs::write(folder.join(PROGRAM_FILE), "P\n").expect("the program");
    let wanted = expected_folder(&program_only("P\n"));
    let left = left_in(folder, &wanted, LIMITS.files).expect("the folder");
    assert_eq!(
        left.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            PROGRAM_FILE,
            "target/",
            "target/debug/",
            "target/debug/example"
        ]
    );
    assert_eq!(
        mismatches(&program_only("P\n"), &exited_cleanly(), &left, LIMITS).len(),
        3
    );
}

fn exited_cleanly() -> Ran {
    Ran {
        ending: Ending::Exited(Some(0)),
        stdout: Vec::new(),
        stderr: Vec::new(),
    }
}

#[test]
fn a_file_is_never_placed_over_another() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    place(workspace.folder(), PROGRAM_FILE, b"P").expect("the first file");
    assert!(place(workspace.folder(), PROGRAM_FILE, b"Q").is_err());
    assert_eq!(
        fs::read_to_string(workspace.folder().join(PROGRAM_FILE)).expect("the file"),
        "P"
    );
}

fn case_lines(expectation: &str, key: &str) -> Vec<String> {
    let prefix = format!("{key}: ");
    expectation
        .lines()
        .filter_map(|line| {
            line.strip_prefix(&prefix)
                .or_else(|| (line == format!("{key}:")).then_some(""))
        })
        .map(str::to_string)
        .collect()
}

fn case_files(expectation: &str) -> Result<Vec<(String, String)>, String> {
    case_lines(expectation, "file")
        .iter()
        .map(|line| {
            let (name, text) = line.split_once(' ').unwrap_or((line, ""));
            unescape(text).map(|text| (name.to_string(), text))
        })
        .collect()
}

fn joined(lines: &[String]) -> String {
    lines.iter().map(|line| format!("{line}\n")).collect()
}

fn canonical(program: &str) -> Result<String, String> {
    parse(program)
        .map(|tree| render(&tree))
        .map_err(|e| format!("{} {}", e.code, e.message))
}

fn case_source(cases: &Path, case: &str, expectation: &str) -> Result<String, String> {
    let written_in_english = cases.join(format!("{case}.pap")).is_file();
    let strict_file = cases.join(format!("{case}.papx"));
    let strict_rows = case_lines(expectation, "strict");
    match (
        written_in_english,
        strict_file.is_file(),
        strict_rows.is_empty(),
    ) {
        (true, false, false) => Ok(joined(&strict_rows)),
        (true, false, true) => Err(format!(
            "spec case `{case}` is written in English but gives no `strict:` code"
        )),
        (false, true, true) => fs::read_to_string(&strict_file)
            .map_err(|e| format!("cannot read spec case `{case}.papx`: {e}")),
        (false, true, false) => Err(format!(
            "spec case `{case}` is strict code, and must not give `strict:` rows as well"
        )),
        (true, true, _) => Err(format!(
            "spec case `{case}` has both a `.pap` and a `.papx` source"
        )),
        (false, false, _) => Err(format!(
            "spec case `{case}` has an expectation but no `.pap` or `.papx` source"
        )),
    }
}

fn english_problems(example: &Example, case: &str, english: &str) -> Vec<String> {
    english_problems_in(&repo_root().join(ENGLISH_CASES), example, case, english)
}

fn english_problems_in(cases: &Path, example: &Example, case: &str, english: &str) -> Vec<String> {
    if cases.join(case).is_dir() {
        return vec![format!(
            "spec case `{case}` holds more than one file, and a guide example is one program"
        )];
    }
    let expectation = match fs::read_to_string(cases.join(format!("{case}.expect"))) {
        Ok(expectation) => expectation,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return vec![format!("there is no spec case `{case}`")];
        }
        Err(e) => return vec![format!("cannot read spec case `{case}`: {e}")],
    };
    let mut problems = Vec::new();
    if case_lines(&expectation, "expect") != ["accept"] {
        problems.push(format!("spec case `{case}` is not an accepted program"));
    }
    if joined(&case_lines(&expectation, "says")) != english {
        problems.push(format!(
            "the draft English differs from the say-back of `{case}`"
        ));
    }
    match case_source(cases, case, &expectation) {
        Ok(strict) => match (canonical(&strict), canonical(&example.program)) {
            (Ok(theirs), Ok(ours)) if theirs == ours => {}
            (Ok(_), Ok(_)) => {
                problems.push(format!("the program is not the strict code of `{case}`"))
            }
            (Err(e), _) => problems.push(format!(
                "the strict code of spec case `{case}` does not parse: {e}"
            )),
            (_, Err(e)) => problems.push(format!("the program does not parse: {e}")),
        },
        Err(problem) => problems.push(problem),
    }
    let case_streams = [
        ("output", example.stdout.clone().unwrap_or_default()),
        ("error", example.stderr.clone().unwrap_or_default()),
        ("input", example.stdin.clone().unwrap_or_default()),
        ("argument", joined(example.args.as_deref().unwrap_or(&[]))),
    ];
    for (key, guide) in case_streams {
        if joined(&case_lines(&expectation, key)) != guide {
            problems.push(format!("its `{key}` differs from spec case `{case}`"));
        }
    }
    match case_files(&expectation) {
        Ok(files) if files == example.files => {}
        Ok(_) => problems.push(format!("its files differ from spec case `{case}`")),
        Err(e) => problems.push(format!(
            "spec case `{case}` has a file line that does not read: {e}"
        )),
    }
    let statuses = case_lines(&expectation, "status");
    if statuses.len() > 1 {
        problems.push(format!("spec case `{case}` gives `status` more than once"));
    }
    let status = statuses.first().map_or(Ok(0), |s| s.parse::<i32>());
    match status {
        Ok(status) if status == example.status.unwrap_or(0) => {}
        Ok(_) => problems.push(format!("its exit status differs from spec case `{case}`")),
        Err(e) => problems.push(format!(
            "spec case `{case}` has a status that does not read: {e}"
        )),
    }
    problems
}

#[test]
fn draft_english_is_the_spec_say_back_of_the_same_program() {
    let mut failures = Vec::new();
    for example in all_examples() {
        for (case, english) in &example.english {
            for problem in english_problems(&example, case, english) {
                failures.push(format!("{}: {problem}", example.location));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_spec_case_that_cannot_match_says_why() {
    for folder_case in ["e1-glossary-file", "e1-statement-in-glossary"] {
        let problems = english_problems(&program_only("P\n"), folder_case, "");
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("more than one file"), "{problems:?}");
    }
    let broken = english_problems(&program_only("function {\n"), "e7-record", "");
    assert!(
        broken
            .iter()
            .any(|p| p.starts_with("the program does not parse: P0001 ")),
        "{broken:?}"
    );
}

#[test]
fn a_spec_case_written_as_strict_code_is_read_from_its_own_file() {
    let cases = repo_root().join(ENGLISH_CASES);
    let expectation = read(&cases.join("e13-floats.expect"));
    let mut example = program_only(&read(&cases.join("e13-floats.papx")));
    example.stdout = Some("ok\n".to_string());
    let says = joined(&case_lines(&expectation, "says"));
    assert_eq!(
        english_problems(&example, "e13-floats", &says),
        Vec::<String>::new()
    );
    let other = program_only("function main() {\n}\n");
    assert!(
        english_problems(&other, "e13-floats", &says)
            .iter()
            .any(|p| p.contains("is not the strict code")),
    );
}

#[test]
fn every_accepted_spec_case_of_one_file_has_exactly_one_source() {
    let cases = repo_root().join(ENGLISH_CASES);
    let mut strict_first = 0;
    let mut problems = Vec::new();
    for entry in fs::read_dir(&cases).expect("the spec cases") {
        let entry_path = entry.expect("a spec case").path();
        let Some(case) = entry_path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".expect"))
        else {
            continue;
        };
        let expectation = read(&entry_path);
        if cases.join(case).is_dir() || case_lines(&expectation, "expect") != ["accept"] {
            continue;
        }
        match case_source(&cases, case, &expectation) {
            Ok(_) if cases.join(format!("{case}.papx")).is_file() => strict_first += 1,
            Ok(_) => {}
            Err(problem) => problems.push(problem),
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(
        strict_first > 0,
        "no accepted spec case is written as strict code"
    );
}

type Sources<'a> = &'a [(&'a str, &'a str)];

#[test]
fn a_spec_case_needs_exactly_one_source() {
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    let cases = workspace.folder();
    let accept = "rule: E6\nexpect: accept\nsays: Say \"hi\".\noutput: hi\n";
    let strict_row = "strict: function main(out_0: Stdout) { print(out_0, \"hi\"); }\n";
    let program = "function main(out_0: Stdout) { print(out_0, \"hi\"); }\n";
    let setups: [(&str, Sources, &str); 6] = [
        ("orphan", &[], "no `.pap` or `.papx` source"),
        (
            "both",
            &[("pap", "Say \"hi\".\n"), ("papx", program)],
            "both a `.pap` and a `.papx`",
        ),
        (
            "english",
            &[("pap", "Say \"hi\".\n")],
            "gives no `strict:` code",
        ),
        (
            "strict",
            &[("papx", program)],
            "must not give `strict:` rows",
        ),
        (
            "twice",
            &[("papx", program)],
            "gives `status` more than once",
        ),
        ("fine", &[("papx", program)], ""),
    ];
    for (case, sources, why) in setups {
        let rows = match case {
            "strict" => format!("{accept}{strict_row}"),
            "twice" => format!("{accept}status: 0\nstatus: 2\n"),
            _ => accept.to_string(),
        };
        fs::write(cases.join(format!("{case}.expect")), rows).expect("an expectation");
        for (extension, text) in sources {
            fs::write(cases.join(format!("{case}.{extension}")), text).expect("a source");
        }
        let mut example = program_only(program);
        example.stdout = Some("hi\n".to_string());
        let problems = english_problems_in(cases, &example, case, "Say \"hi\".\n");
        if why.is_empty() {
            assert_eq!(problems, Vec::<String>::new(), "{case}");
        } else {
            assert!(
                problems.iter().any(|p| p.contains(why)),
                "{case}: {problems:?}"
            );
        }
    }
}

#[test]
fn a_spec_case_file_is_read_exactly() {
    let expectation = "file: a.txt one\\ntwo\nfile: b.txt last\nfile: empty.txt\n";
    assert_eq!(
        case_files(expectation),
        Ok(vec![
            ("a.txt".to_string(), "one\ntwo".to_string()),
            ("b.txt".to_string(), "last".to_string()),
            ("empty.txt".to_string(), String::new()),
        ])
    );
    assert!(case_files("file: a.txt bad\\q\n").is_err());
}

#[test]
fn a_filler_that_draws_nothing_is_refused_wherever_it_stands() {
    for filler in BLANK_CHARACTERS {
        assert_eq!(
            character_problem(&format!("h{filler}i")),
            Some(format!(
                "line 1: {REFUSED_CHARACTER} (U+{:04X})",
                u32::from(filler)
            ))
        );
    }
}

#[test]
fn a_combining_mark_after_a_quote_an_autolink_or_a_link_is_refused() {
    for page in [
        ">\u{301} quoted\n",
        "See <https://example.com>\u{301} now.\n",
        "See [the spec](/spec/pappaya-v0.md)\u{301} now.\n",
    ] {
        assert_eq!(
            examples("page", page).expect_err("a lone combining mark"),
            format!("page: line 1: {LONE_MARK} (U+0301)"),
            "{page}"
        );
    }
}

#[test]
fn a_character_reference_to_a_combining_mark_in_prose_is_refused() {
    assert_eq!(
        examples("page", "A mark &#x301; here.\n").expect_err("a referenced mark"),
        format!("page: line 1: {REFERENCE} (U+0301)")
    );
    let plain =
        "Ham &amp; eggs \\* in a cafe\u{301} \\* here.\n\n```papx\nP\n```\n```status\n0\n```\n";
    assert_eq!(examples("page", plain).expect("plain references").len(), 1);
}

fn put(folder: &Path, name: &str, bytes: &[u8]) {
    fs::write(folder.join(name), bytes).expect("a file");
}

const STRICT_PROBE: &[u8] = b"```papx\nfunction main() {}\n```\n```status\n1\n```\n";

#[test]
fn the_guide_folder_holds_only_its_readme_and_md_pages() {
    let probe = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    let folder = probe.folder();
    put(folder, "README.md", b"# Guide\n");
    put(folder, ".DS_Store", b"\0\0\0\x01Bud1");
    put(folder, ".03-loops.md.swp", b"b0VIM");
    let kept = pages_in(folder).expect("local clutter git ignores is skipped");
    assert_eq!(
        kept,
        vec![(format!("{GUIDE}/README.md"), "# Guide\n".to_string())]
    );
    put(folder, "14-probe.markdown", STRICT_PROBE);
    put(folder, "01-not-text.md", b"\xff\xfe not text");
    assert_eq!(
        pages_in(folder).expect_err("an unexpected page is refused before any is read"),
        format!("{GUIDE}/14-probe.markdown {UNEXPECTED_ENTRY}")
    );
    fs::remove_file(folder.join("14-probe.markdown")).expect("the probe goes");
    let unreadable = pages_in(folder).expect_err("a page that is not text");
    assert!(
        unreadable.starts_with(&format!("{GUIDE}/01-not-text.md: ")),
        "{unreadable}"
    );
    let mixed = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    put(mixed.folder(), "README.md", b"\xff\xfe not text");
    put(mixed.folder(), "14-probe.markdown", STRICT_PROBE);
    assert_eq!(
        pages_in(mixed.folder()).expect_err("the probe is refused before README.md is read"),
        format!("{GUIDE}/14-probe.markdown {UNEXPECTED_ENTRY}")
    );
    for name in ["03-loops.md", ".DS_Store"] {
        let nested = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
        put(nested.folder(), "README.md", b"# Guide\n");
        fs::create_dir(nested.folder().join(name)).expect("a folder");
        assert_eq!(
            pages_in(nested.folder()).expect_err("a folder is refused"),
            format!("{GUIDE}/{name} {UNEXPECTED_ENTRY}")
        );
    }
}

#[cfg(unix)]
#[test]
fn a_link_named_like_clutter_is_refused() {
    let probe = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    put(probe.folder(), "README.md", b"# Guide\n");
    std::os::unix::fs::symlink("README.md", probe.folder().join("x.swp")).expect("a link");
    assert_eq!(
        pages_in(probe.folder()).expect_err("a link is refused"),
        format!("{GUIDE}/x.swp {UNEXPECTED_ENTRY}")
    );
}

fn git_ignores(name: &str) -> bool {
    let status = Command::new("git")
        .current_dir(repo_root())
        .args(["check-ignore", "-q", "--no-index"])
        .arg(format!("{GUIDE}/{name}"))
        .status()
        .expect("git starts");
    match status.code() {
        Some(0) => true,
        Some(1) => false,
        other => panic!("git check-ignore {name} ended with {other:?}"),
    }
}

#[test]
fn the_guide_skips_exactly_the_clutter_git_ignores() {
    let ignored = read(&repo_root().join(".gitignore"));
    for pattern in LOCAL_CLUTTER {
        assert!(
            ignored.lines().any(|line| line == pattern),
            "{pattern} is skipped in the guide folder but .gitignore does not ignore it"
        );
    }
    for name in [".DS_Store", "a.swp", "A.SWP"] {
        assert_eq!(guide_skips(name), git_ignores(name), "{name}");
    }
}

fn guide_skips(name: &str) -> bool {
    let probe = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    put(probe.folder(), README, b"# Guide\n");
    put(probe.folder(), name, b"clutter");
    match pages_in(probe.folder()) {
        Ok(_) => true,
        Err(e) if e == format!("{GUIDE}/{name} {UNEXPECTED_ENTRY}") => false,
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn pages_are_read_in_filename_order_and_the_readme_is_no_page() {
    let guide = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    for name in [README, "10-b.md", "02-a.md", "1-c.md"] {
        put(guide.folder(), name, STRICT_PROBE);
    }
    let found = examples_in(guide.folder(), checkout_ignores_case()).expect("a readable guide");
    assert_eq!(
        found
            .iter()
            .map(|example| example.location.as_str())
            .collect::<Vec<_>>(),
        [
            format!("{GUIDE}/02-a.md:1"),
            format!("{GUIDE}/1-c.md:1"),
            format!("{GUIDE}/10-b.md:1")
        ]
    );
}

#[test]
fn each_numbered_page_runs_a_program() {
    let pages = guide_pages();
    let numbered: Vec<&(String, String)> = pages
        .iter()
        .filter(|(page, _)| page_name(page).starts_with(|c: char| c.is_ascii_digit()))
        .collect();
    assert!(!numbered.is_empty());
    for (page, markdown) in numbered {
        let found = examples(page, markdown).expect("a well-formed page");
        assert!(!found.is_empty(), "{page} has no tested example");
    }
}

fn probe_problems(page: &str) -> Vec<String> {
    let guide = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    put(guide.folder(), "README.md", b"# Guide\n");
    put(guide.folder(), "99-probe.md", page.as_bytes());
    let found =
        examples_in(guide.folder(), checkout_ignores_case()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        found
            .iter()
            .map(|example| example.location.as_str())
            .collect::<Vec<_>>(),
        [format!("{GUIDE}/99-probe.md:1")]
    );
    run_problems(&found[0], LIMITS)
}

fn chapter_one(name: &str) -> String {
    read(&repo_root().join(CHAPTER_ONE).join(name))
}

fn english_page(program: &str, blocks: &str) -> String {
    format!("```pap\n{program}```\n{blocks}")
}

fn steps_of(problems: &[String]) -> BTreeSet<&str> {
    problems
        .iter()
        .filter_map(|problem| problem.split_once(" (")?.1.split_once("): "))
        .map(|(step, _)| step)
        .collect()
}

#[test]
fn a_probe_page_is_found_by_its_name_and_the_accepted_sum_passes_the_full_gate() {
    let sum = chapter_one("sum.pap");
    let ran = "```stdout\n55\n```\n```status\n0\n```\n";
    for command in [
        "",
        "```command\npappaya run example.pap\n```\n",
        "```command\npappaya build example.pap\n```\n",
        "```command\npappaya build example.pap -o adder\n```\n",
    ] {
        let page = english_page(&sum, &format!("{command}{ran}"));
        assert_eq!(probe_problems(&page), Vec::<String>::new(), "{page}");
    }
    for checked in [
        "```command\npappaya check example.pap\n```\n```status\n0\n```\n",
        "```command\npappaya check --json example.pap\n```\n```stdout\n{\"refusals\":[]}\n```\n```status\n0\n```\n",
    ] {
        let page = english_page(&sum, checked);
        assert_eq!(probe_problems(&page), Vec::<String>::new(), "{page}");
    }
    let explained = english_page(&sum, &explain_blocks(&said_back(&sum), 0));
    assert_eq!(
        probe_problems(&explained),
        Vec::<String>::new(),
        "{explained}"
    );
}

fn said_back(program: &str) -> String {
    let said = checked_with(&["explain", ENGLISH_FILE], program);
    assert_eq!(said.ending, Ending::Exited(Some(0)));
    String::from_utf8(said.stdout).expect("text")
}

fn explain_blocks(stdout: &str, status: i32) -> String {
    format!(
        "```command\npappaya explain example.pap\n```\n```stdout\n{stdout}```\n```status\n{status}\n```\n"
    )
}

#[test]
fn an_explain_command_holds_the_say_back_to_its_stdout_block() {
    let sum = chapter_one("sum.pap");
    let said = said_back(&sum);
    let drifted = said.replacen("Say the total.", "Say the total,", 1);
    assert_ne!(drifted, said);
    let problems = probe_problems(&english_page(&sum, &explain_blocks(&drifted, 0)));
    assert_eq!(
        steps_of(&problems),
        BTreeSet::from(["pappaya explain example.pap"])
    );
    assert!(
        problems.iter().all(|p| p.contains(&format!(
            "standard output: the ```stdout block at {GUIDE}/99-probe.md:10 says"
        ))),
        "{problems:?}"
    );
    let refused = chapter_one("sum-refused.pap");
    let stderr = checked_refusal(&refused);
    let refusal = english_page(
        &refused,
        &format!(
            "```command\npappaya explain example.pap\n```\n```stderr\n{stderr}```\n```status\n3\n```\n"
        ),
    );
    assert_eq!(probe_problems(&refusal), Vec::<String>::new());
}

#[test]
fn a_wrong_stdout_fails_naming_the_page_and_the_block() {
    let page = english_page(
        &chapter_one("sum.pap"),
        "```stdout\n56\n```\n```status\n0\n```\n",
    );
    let problems = probe_problems(&page);
    assert_eq!(
        steps_of(&problems),
        BTreeSet::from(["./example", "pappaya run example.pap"])
    );
    for problem in &problems {
        assert!(
            problem.starts_with(&format!("{GUIDE}/99-probe.md:1 ("))
                && problem.contains(&format!(
                    "standard output: the ```stdout block at {GUIDE}/99-probe.md:7 says\n56\n"
                )),
            "{problem}"
        );
    }
}

#[test]
fn an_accepted_explain_is_held_to_a_passing_explain_as_well_as_to_its_blocks() {
    let sum = chapter_one("sum.pap");
    let said = said_back(&sum);
    let explain = "```command\npappaya explain example.pap\n```\n";
    for conflicting in [
        format!("{explain}```stdout\n{said}```\n```status\n1\n```\n"),
        format!("{explain}```stdout\n{said}```\n```stderr\nx\n```\n```status\n0\n```\n"),
        format!(
            "{explain}```stdout\n{said}```\n```file-after note.txt\nx\n```\n```status\n0\n```\n"
        ),
    ] {
        let page = english_page(&sum, &conflicting);
        assert_eq!(
            steps_of(&probe_problems(&page)),
            BTreeSet::from(["pappaya explain example.pap"]),
            "{page}"
        );
    }
    let page = english_page(
        &sum,
        &format!(
            "{explain}```stdout\n{said}```\n```stderr\nx\n```\n```file-after note.txt\nx\n```\n```status\n1\n```\n"
        ),
    );
    let example = first_example(&page);
    let blocks = wanted_of(&example);
    let wanted = explain_wanted(&example, &blocks, said.as_bytes());
    let as_the_blocks_say = Ran {
        ending: Ending::Exited(Some(1)),
        stdout: said.clone().into_bytes(),
        stderr: b"x\n".to_vec(),
    };
    let left = blocks.folder.clone();
    let found: Vec<Vec<String>> = wanted
        .iter()
        .map(|want| differences(want, &as_the_blocks_say, &left, LIMITS))
        .collect();
    assert_eq!(found.len(), 2);
    assert_eq!(found[1], Vec::<String>::new());
    assert_eq!(found[0].len(), 3, "{:?}", found[0]);
    assert!(found[0][0].starts_with("exit status: a passing `pappaya explain` says Some(0)"));
    assert!(found[0][1].starts_with("standard error: a passing `pappaya explain` says"));
    assert!(found[0][2].starts_with("file note.txt: the program left it"));
}

fn checked_with(words: &[&str], program: &str) -> Ran {
    let folder = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    place(folder.folder(), ENGLISH_FILE, program.as_bytes()).expect("the program");
    run_in(folder.folder(), pappaya(), &words_of(words), None, LIMITS).expect("a check")
}

fn checked_refusal(program: &str) -> String {
    let ran = checked_with(&["check", ENGLISH_FILE], program);
    assert_eq!(ran.ending, Ending::Exited(Some(REFUSED)));
    String::from_utf8(ran.stderr).expect("text")
}

#[test]
fn the_refused_sum_with_its_exact_stderr_passes_check_run_build_and_explain() {
    let refused = chapter_one("sum-refused.pap");
    let stderr = checked_refusal(&refused);
    assert!(
        stderr.starts_with("G0005 (E4) at example.pap, sentence 3 (example.pap:3:1): "),
        "{stderr}"
    );
    let page = english_page(
        &refused,
        &format!("```stderr\n{stderr}```\n```status\n3\n```\n"),
    );
    assert_eq!(probe_problems(&page), Vec::<String>::new());
    let built = english_page(
        &refused,
        &format!(
            "```command\npappaya build example.pap -o adder\n```\n```stderr\n{stderr}```\n```status\n3\n```\n"
        ),
    );
    assert_eq!(probe_problems(&built), Vec::<String>::new());
}

#[test]
fn a_refused_sum_whose_stderr_differs_by_one_character_fails_on_check_run_build_and_explain() {
    let refused = chapter_one("sum-refused.pap");
    let stderr = checked_refusal(&refused).replacen("the totl.", "the totl,", 1);
    let page = english_page(
        &refused,
        &format!("```stderr\n{stderr}```\n```status\n3\n```\n"),
    );
    let problems = probe_problems(&page);
    assert_eq!(
        steps_of(&problems),
        BTreeSet::from([
            "pappaya build example.pap",
            "pappaya check example.pap",
            "pappaya explain example.pap",
            "pappaya run example.pap"
        ])
    );
    assert!(
        problems
            .iter()
            .all(|p| p.contains("standard error: the ```stderr block")),
        "{problems:?}"
    );
}

#[test]
fn the_say_back_of_the_sum_passes_and_one_refused_or_of_another_program_fails() {
    let sum = english_example(&chapter_one("sum.pap"));
    let said = checked_with(&["explain", ENGLISH_FILE], &sum.program);
    assert_eq!(said.ending, Ending::Exited(Some(0)));
    assert_eq!(
        said_back_problems(&sum, &said.stdout, LIMITS),
        Vec::<String>::new()
    );
    let other = said_back_problems(&sum, b"Say 1.\n", LIMITS);
    assert_eq!(
        steps_of(&other),
        BTreeSet::from(["pappaya explain example.pap"])
    );
    assert!(
        other
            .iter()
            .all(|p| p.ends_with("its say-back maps to other strict code than the example")),
        "{other:?}"
    );
    let refused = said_back_problems(&sum, chapter_one("sum-refused.pap").as_bytes(), LIMITS);
    assert_eq!(
        steps_of(&refused),
        BTreeSet::from(["pappaya check said.pap", "pappaya explain example.pap"])
    );
    assert_eq!(
        said_back_problems(&sum, b"\xff", LIMITS),
        [format!(
            "{} (pappaya explain example.pap): its say-back is not UTF-8",
            sum.location
        )]
    );
}

#[test]
fn a_build_named_with_o_that_succeeds_still_fails_on_a_wrong_run() {
    let page = english_page(
        &chapter_one("sum.pap"),
        "```command\npappaya build example.pap -o adder\n```\n```stdout\n56\n```\n```status\n0\n```\n",
    );
    let problems = probe_problems(&page);
    let mut failed = vec!["./adder", "pappaya run example.pap"];
    if cfg!(unix) {
        failed.push("env -i ./adder");
    }
    assert_eq!(steps_of(&problems), BTreeSet::from_iter(failed));
}

#[test]
fn an_english_page_with_a_papx_block_or_a_command_its_command_block_does_not_support_is_refused() {
    let sum = chapter_one("sum.pap");
    let strict = "```papx\nP\n```\n```status\n0\n```\n";
    let english = english_page(&sum, "```status\n0\n```\n");
    assert_eq!(
        examples("page", &format!("{english}{strict}")).expect_err("a mixed page"),
        format!("page:10: {MIXED}")
    );
    assert_eq!(
        examples("page", &format!("{strict}{english}")).expect_err("a mixed page"),
        format!("page:7: {MIXED}")
    );
    let draft = english_page(&sum, "```status\n0\n```\n```pap e8-chain\nSay 1.\n```\n");
    assert!(
        examples("page", &draft)
            .expect_err("a draft under English")
            .contains("belongs under a strict program"),
    );
    for command in [
        "pappaya check example.papx",
        "pappaya run example.pap extra",
        "pappaya build -o adder example.pap",
        "pappaya build example.pap -o ../adder",
        "pappaya build example.pap -o EXAMPLE.PAP",
        "pappaya build example.pap -o",
        "pappaya explain example.pap extra",
        "pappaya fmt example.pap",
        "pappaya  run example.pap",
    ] {
        let page = english_page(
            &sum,
            &format!("```command\n{command}\n```\n```status\n0\n```\n"),
        );
        let refused =
            examples("page", &page).expect_err("a command a command block does not support");
        assert!(
            refused.contains("a ```command block on an English page holds exactly one of"),
            "{command}: {refused}"
        );
    }
}

const FIRST_PAGE: &str = "01-a-first-program.md";

fn expected(fixture: &str, key: &str) -> Vec<String> {
    case_lines(&chapter_one(fixture), key)
}

fn expected_status(fixture: &str) -> i32 {
    match expected(fixture, "status").as_slice() {
        [status] => status_of(status).unwrap_or_else(|e| panic!("{fixture}: {e}")),
        found => panic!("{fixture} gives the statuses {found:?}"),
    }
}

fn pappaya_words(line: &str) -> Option<Vec<String>> {
    Some(words_of(&line.split(' ').collect::<Vec<_>>()))
}

#[test]
fn the_first_page_runs_the_chapter_one_sum_and_its_refusal_in_english_alone() {
    let page = format!("{GUIDE}/{FIRST_PAGE}");
    let found = examples(&page, &read(&repo_root().join(&page))).unwrap_or_else(|e| panic!("{e}"));
    let sum = chapter_one("sum.pap");
    let refused = chapter_one("sum-refused.pap");
    let printed = joined(&expected("sum.expect", "output"));
    let heading = expected("sum-refused.expect", "diagnostic")
        .concat()
        .replace("sum-refused.pap", ENGLISH_FILE);
    assert!(
        heading.contains(", sentence 3 (example.pap:3:1): 1. Add the number to the totl."),
        "{heading}"
    );
    let accepted = Some(expected_status("sum.expect"));
    assert_eq!(
        found
            .iter()
            .map(|example| (
                example.language,
                example.program.as_str(),
                example.command.clone(),
                example.stdout.as_deref(),
                example
                    .stderr
                    .as_deref()
                    .and_then(|said| said.lines().next()),
                example.status,
            ))
            .collect::<Vec<_>>(),
        [
            (
                Language::English,
                sum.as_str(),
                pappaya_words("check example.pap"),
                None,
                None,
                Some(0)
            ),
            (
                Language::English,
                sum.as_str(),
                pappaya_words("run example.pap"),
                Some(printed.as_str()),
                None,
                accepted
            ),
            (
                Language::English,
                sum.as_str(),
                pappaya_words("build example.pap"),
                Some(printed.as_str()),
                None,
                accepted
            ),
            (
                Language::English,
                refused.as_str(),
                pappaya_words("check example.pap"),
                None,
                Some(heading.as_str()),
                Some(expected_status("sum-refused.expect"))
            ),
        ]
    );
}

#[test]
fn an_argument_a_shell_would_change_reaches_the_program_unchanged_from_its_block() {
    let page = "```papx\nfunction main(out: Stdout, args: List[String]) {\n    write(out, join(args, \",\"));\n    write(out, \"\\n\");\n}\n```\n```args\n=ls\n$HOME\n```\n```stdout\n=ls,$HOME\n```\n```status\n0\n```\n";
    let found = examples("page", page).expect("a well-formed page");
    assert_eq!(
        found[0].args,
        Some(vec!["=ls".to_string(), "$HOME".to_string()])
    );
    let (ran, left) = run_alone(&found[0], LIMITS);
    assert_eq!(
        mismatches(&found[0], &ran, &left, LIMITS),
        Vec::<String>::new()
    );
}

#[test]
fn the_guide_reader_takes_every_fact_from_its_blocks() {
    let page = "Some words.\n\n```papx\nP\n```\n\nIt prints:\n\n```stdout\nhi\n```\n\nIt exits with status:\n\n```status\n1\n```\n\nDraft English:\n\n```pap e8-chain\nSay hi.\n```\n";
    let found = examples("page", page).expect("a well-formed page");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].program, "P\n");
    assert_eq!(found[0].stdout.as_deref(), Some("hi\n"));
    assert_eq!(found[0].status, Some(1));
    assert_eq!(
        found[0].english,
        vec![("e8-chain".to_string(), "Say hi.\n".to_string())]
    );
    let two = "```papx\nP\n```\n```stdout\na\n```\n```status\n0\n```\n```papx\nP\n```\n```status\n1\n```\n";
    let found = examples("page", two).expect("a well-formed page");
    assert_eq!(found.len(), 2);
    assert_eq!(
        (
            found[1].program.as_str(),
            found[1].stdout.as_deref(),
            found[1].status
        ),
        ("P\n", None, Some(1))
    );
    let tool =
        "```papx\nP\n```\n```command\npappaya check --json example.papx\n```\n```status\n3\n```\n";
    let found = examples("page", tool).expect("a well-formed page");
    assert_eq!(
        found[0].command,
        Some(vec![
            "check".to_string(),
            "--json".to_string(),
            PROGRAM_FILE.to_string()
        ])
    );
    let file = "```papx\nP\n```\n```file a.txt no-newline\nx\n```\n```file c.txt\nz\n```\n```file-after b.txt no-newline\ny\n```\n```status\n0\n```\n";
    let found = examples("page", file).expect("a well-formed page");
    assert_eq!(
        found[0].files,
        vec![
            ("a.txt".to_string(), "x".to_string()),
            ("c.txt".to_string(), "z\n".to_string())
        ]
    );
    assert_eq!(
        found[0].afterwards,
        vec![("b.txt".to_string(), "y".to_string())]
    );
    let streams = "```papx\nP\n```\n```stdin no-newline\na\nb\n```\n```stdout no-newline\nc\n```\n```stderr no-newline\nd\n```\n```status\n0\n```\n";
    let found = examples("page", streams).expect("a well-formed page");
    assert_eq!(
        (
            found[0].stdin.as_deref(),
            found[0].stdout.as_deref(),
            found[0].stderr.as_deref()
        ),
        (Some("a\nb"), Some("c"), Some("d"))
    );
}

#[test]
fn the_guide_reader_ignores_prose_even_when_it_reads_like_a_fact() {
    for prose in [
        "It exits with status 1.",
        "**It exits with status 1.**",
        "It prints:\n\nsomething else",
        "![It exits with status 1.](run.png)",
        "[Run details](README.md \"\nIt exits with status 1.\n\")",
        "[details]: README.md \"\nIt exits with status 1.\n\"",
        "See `\nIt exits with status 1.\n` here.",
        "> It exits with status 1.",
        "- It exits with status 1.\n  1. It exits with status 1.",
        "| Status |\n|---|\n| It exits with status 1. |",
    ] {
        let without = format!("```papx\nP\n```\n\n{prose}\n");
        match examples("page", &without) {
            Ok(found) => panic!("accepted with {:?}:\n{without}", found[0].status),
            Err(e) => assert!(
                e.contains("has no ```status block"),
                "refused for `{e}`:\n{without}"
            ),
        }
        let with = format!("```papx\nP\n```\n\n{prose}\n\n```status\n0\n```\n\n{prose}\n");
        let found = examples("page", &with).unwrap_or_else(|e| panic!("{e}:\n{with}"));
        assert_eq!(
            (found.len(), found[0].status, found[0].stdout.as_deref()),
            (1, Some(0), None),
            "{with}"
        );
    }
}

#[test]
fn the_refused_characters_follow_the_unicode_version_of_their_tables() {
    assert_eq!(unicode_properties::UNICODE_VERSION, PROPERTIES_VERSION);
}

#[test]
fn the_guide_reader_refuses_what_it_cannot_check() {
    let valid = "```papx\nP\n```\n```status\n0\n```\n";
    let unknown = "is not a block the test knows";
    let refused = [
        ("```papx\nP\n```\n", "has no ```status block"),
        ("```papx\nP\n```\n```text\nhi\n```\n", unknown),
        ("```papx\nP\n```\n```rust\nfn main() {}\n```\n", unknown),
        ("```papx\nP\n```\n```\nhi\n```\n", unknown),
        ("```papx extra\nP\n```\n", unknown),
        ("```papx\nP\n```\n```STDOUT\nhi\n```\n", unknown),
        ("```papx\nP\n```\n```stdout  no-newline\nhi\n```\n", unknown),
        (
            "```papx\nP\n```\n```stdout no-newline extra\nhi\n```\n",
            unknown,
        ),
        ("```papx\nP\n```\n```stdout\tno-newline\nhi\n```\n", unknown),
        ("```papx\nP\n```\n```args no-newline\na\n```\n", unknown),
        ("```papx\nP\n```\n```status no-newline\n0\n```\n", unknown),
        (
            "```papx\nP\n```\n```command no-newline\npappaya check example.papx\n```\n",
            unknown,
        ),
        (
            "```papx\nP\n```\n```pap ../e8-chain\nSay 1.\n```\n",
            unknown,
        ),
        (
            "```papx\nP\n```\n```pap e8-chain extra\nSay 1.\n```\n",
            unknown,
        ),
        ("```papx\nP\n```\n```file\nhi\n```\n", unknown),
        ("```papx\nP\n```\n```file-after\nhi\n```\n", unknown),
        (
            "```papx\nP\n```\n```stdout\na\n```\n```stdout\nb\n```\n```status\n0\n```\n",
            "gives standard output twice",
        ),
        (
            "```papx\nP\n```\n```args\na\n```\n```args\nb\n```\n```status\n0\n```\n",
            "gives arguments twice",
        ),
        ("```stdout\nhi\n```\n", "a block before any program"),
        (
            "```status\n0\n```\n```papx\nP\n```\n```status\n0\n```\n",
            "a block before any program",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n```stdout\nhi\n```\n",
            "after its ```status block",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n```status\n1\n```\n",
            "after its ```status block",
        ),
        (
            "```papx\nP\n```\n```status\n0x\n```\n",
            "holds one exit status",
        ),
        ("```papx\nP\n```\n```status\n```\n", "holds one exit status"),
        (
            "```papx\nP\n```\n```status\n256\n```\n",
            "holds one exit status",
        ),
        (
            "```papx\nP\n```\n```status\n01\n```\n",
            "holds one exit status",
        ),
        (
            "```papx\nP\n```\n```status\n+1\n```\n",
            "holds one exit status",
        ),
        (
            "```papx\nP\n```\n```status\n-1\n```\n",
            "holds one exit status",
        ),
        (
            "```papx\nP\n```\n```status\n 1\n```\n",
            "holds one exit status",
        ),
        (
            "```papx\nP\n```\n```status\n1\n2\n```\n",
            "holds one exit status",
        ),
        ("```papx\nP\n", "never closes"),
        (
            "```papx\nfunction main() {}\n```\n```file sample.txt\ntext\n```\t\n```papx\nfunction main() -> Int { return 42; }\n```\n```status\n0\n```\n",
            "may not end with white space",
        ),
        (
            "```papx\nP\n```\n```stdout\nhi\n   ```  \t\nmore\n```\n```status\n0\n```\n",
            "may not end with white space",
        ),
        (
            "```papx\nfunction main() {}\n```\n```file sample.txt\ntext\r```\t\r```papx\rfunction main() -> Int { return 42; }\n```\n```status\n0\n```\n",
            "a carriage return not followed by a line feed",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\r",
            "a carriage return not followed by a line feed",
        ),
        (
            "\u{feff}```papx\nfunction main() -> Int { return 42; }\n```\n",
            "a byte order mark (U+FEFF)",
        ),
        ("\u{feff}---\ntitle: x\n---\n", "a byte order mark (U+FEFF)"),
        ("a\0b\n", "a NUL character (U+0000)"),
        (
            "```papx\nP\n```\n```status\n0\n```\n\0",
            "a NUL character (U+0000)",
        ),
        (
            "```papx\nP\n```\n```stdout\nhi\u{feff}\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+FEFF)",
        ),
        (
            "```papx\nP\n```\n```stdout\nhi\u{200b}\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+200B)",
        ),
        (
            "```papx\nfunction main(out: Stdout) { write(out, \"\u{202e}ab\"); }\n```\n```stdout no-newline\n\u{202e}ab\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+202E)",
        ),
        (
            "```papx\nP\n```\n```stdout\nab\u{2066}c\u{2069}\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+2066)",
        ),
        (
            "```papx\nP\n```\n```stdout\nco\u{ad}op\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+00AD)",
        ),
        (
            "```papx\nP\u{2028}Q\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+2028)",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n\u{e0041}",
            "an invisible, control or format character (U+E0041)",
        ),
        (
            "```papx\nP\n```\n```stdout\nh\u{1b}i\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+001B)",
        ),
        (
            "```papx\nP\n```\n```stdout\nh\u{07}i\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+0007)",
        ),
        (
            "```papx\nP\n```\n```stdout\nh\u{0b}i\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+000B)",
        ),
        (
            "```papx\nP\n```\n```stdout\nh\u{0c}i\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+000C)",
        ),
        (
            "```papx\nP\n```\n```stdout\nh\u{85}i\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+0085)",
        ),
        (
            "```papx\nP\n```\n```stdout\nh\u{7f}i\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+007F)",
        ),
        (
            "```papx\nP\n```\n```stdout\nh\u{3164}i\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+3164)",
        ),
        (
            "```papx\nP\n```\n```stdout\nh\u{fe0f}i\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+FE0F)",
        ),
        (
            "```papx\nP\n```\n```stdout\nh\u{e0100}i\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+E0100)",
        ),
        (
            "```papx\nP\n```\n```stdout\nh\u{e0002}i\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+E0002)",
        ),
        (
            "```papx\nP\n```\n```stdout\nh\u{034f}i\n```\n```status\n0\n```\n",
            "an invisible, control or format character (U+034F)",
        ),
        (
            "```papx\nP\n```\n```stdout\nh \u{301}i\n```\n```status\n0\n```\n",
            LONE_MARK,
        ),
        (
            "```papx\nP\n```\n```stdout\n`\u{301}x`\n```\n```status\n0\n```\n",
            "line 5: a page may not hold a combining mark after white space, after a Markdown sign",
        ),
        (
            "A `\u{20dd}` mark.\n\n```papx\nP\n```\n```status\n0\n```\n",
            "line 1: a page may not hold a combining mark after white space, after a Markdown sign",
        ),
        (
            "A *\u{301}b.\n\n```papx\nP\n```\n```status\n0\n```\n",
            "line 1: a page may not hold a combining mark after white space, after a Markdown sign",
        ),
        (
            "A _\u{301}b.\n\n```papx\nP\n```\n```status\n0\n```\n",
            "line 1: a page may not hold a combining mark after white space, after a Markdown sign",
        ),
        (
            "A ~~\u{301}b.\n\n```papx\nP\n```\n```status\n0\n```\n",
            "line 1: a page may not hold a combining mark after white space, after a Markdown sign",
        ),
        (
            "A [\u{301}b.\n\n```papx\nP\n```\n```status\n0\n```\n",
            "line 1: a page may not hold a combining mark after white space, after a Markdown sign",
        ),
        (
            "A |\u{301}b.\n\n```papx\nP\n```\n```status\n0\n```\n",
            "line 1: a page may not hold a combining mark after white space, after a Markdown sign",
        ),
        (
            "```papx\nP\n```\n```stdout\nhi  \n```\n```status\n0\n```\n",
            "line 5: a line may not end with white space",
        ),
        (
            "```papx\nP\n```\n```stdout\nhi\t\n```\n```status\n0\n```\n",
            "line 5: a line may not end with white space",
        ),
        (
            "```papx\nP\n```\n```stdout\nhi\u{a0}\n```\n```status\n0\n```\n",
            "line 5: a line may not end with white space",
        ),
        (
            "```papx\r\nP\r\n```\r\n```stdout\r\nhi\u{3000}\r\n```\r\n```status\r\n0\r\n```\r\n",
            "line 5: a line may not end with white space",
        ),
        (
            "```papx\nP\n```\n```file  no-newline\nhi\n```\n```status\n0\n```\n",
            unknown,
        ),
        (
            "```papx\nP\n```\n```file-after  no-newline\nhi\n```\n```status\n0\n```\n",
            unknown,
        ),
        (
            "```papx\nP\n```\n```file \nhi\n```\n```status\n0\n```\n",
            "may not end with white space",
        ),
        (
            "Run it[^1].\n\n[^1]: ```status\n    1\n    ```\n\n```papx\nP\n```\n```status\n0\n```\n",
            "a footnote",
        ),
        (
            "Run it[^1].\n\n[^1]: ```papx\n    function main() {\n        while true {\n        }\n    }\n    ```\n\n```papx\nfunction main() {\n}\n```\n```status\n0\n```\n",
            "a footnote",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n\nSee the note[^a].\n\n[^a]: A plain note.\n",
            "a footnote",
        ),
        (
            "---\ntitle: x\n---\n\n```papx\nP\n```\n```status\n0\n```\n",
            "a page cannot start with `---`",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n\n$$\n```papx\nQ\n```\n$$\n",
            "math cannot be checked",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n\nIt costs $x$ to run.\n",
            "math cannot be checked",
        ),
        (
            "```papx\nP\n```\n```status \n0\n```\n",
            "may not end with white space",
        ),
        (
            "```papx\nP\n```\n```status\t\n0\n```\n",
            "may not end with white space",
        ),
        ("```papx\nP\n```\n``` status\n0\n```\n", "written exactly"),
        (
            "```papx\nP\n```\n```stat&#117;s\n0\n```\n",
            "written exactly",
        ),
        (
            "```papx\nP\n```\n```stdout no&#45;newline\nhi\n```\n```status\n0\n```\n",
            "written exactly",
        ),
        (
            "```papx\nP\n```\n```file\\-after a.txt\nhi\n```\n```status\n0\n```\n",
            "written exactly",
        ),
        (
            "```papx\nfunction main() {\n    // a note\n}\n```\n```status\n0\n```\n",
            "has no comments",
        ),
        (
            "```papx\nfunction main() {\n    let s = \"\\\"\"; /* note */\n}\n```\n```status\n0\n```\n",
            "has no comments",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n```pap e8-chain\nSay 1. // a note\n```\n",
            "draft English holds",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n~~~papx\nQ\n~~~\n",
            "must open with ```",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n  ```papx\n  Q\n  ```\n",
            "must open with ```",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n> ```papx\n> Q\n> ```\n",
            "must open with ```",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n- ```status\n  1\n  ```\n",
            "must open with ```",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n\n    function main() {}\n",
            "an indented line",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n>     function main() {}\n",
            "an indented line",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n> > \tfunction main() {}\n",
            "an indented line",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n-     function main() {}\n",
            "an indented line",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n1. >     function main() {}\n",
            "an indented line",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n\n \tfunction main() {}\n",
            "an indented line",
        ),
        (
            "```papx\nP\n  ```\nQ\n```\n```status\n0\n```\n",
            "must close with ```",
        ),
        (
            "```papx\nP\n````\n```status\n0\n```\n",
            "must close with ```",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n<pre>function main() {}</pre>\n",
            "raw HTML",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n> <PRE>function main() {}</PRE>\n",
            "raw HTML",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\n<div><pre><code>function main() {}</code></pre></div>\n",
            "raw HTML",
        ),
        (
            "```papx\nP\n```\n<!--\n```status\n1\n```\n-->\n```status\n0\n```\n",
            "raw HTML",
        ),
        (
            "```papx\nP\n```\n<script>\n```papx\nQ\n```\n</script>\n```status\n0\n```\n",
            "raw HTML",
        ),
        (
            "```papx\nP\n```\n```status\n0\n```\nSome prose <!-- hidden --> here.\n",
            "raw HTML",
        ),
        (
            "```papx\nP\n```\n```file example.papx\nQ\n```\n```status\n0\n```\n",
            "the program's own file",
        ),
        (
            "```papx\nP\n```\n```file EXAMPLE.PAPX\nQ\n```\n```status\n0\n```\n",
            "the program's own file",
        ),
        (
            "```papx\nP\n```\n```file ../escape.txt\nQ\n```\n```status\n0\n```\n",
            "not a plain file name",
        ),
        (
            "```papx\nP\n```\n```file a.txt\nQ\n```\n```file A.txt\nR\n```\n```status\n0\n```\n",
            "given twice",
        ),
        (
            "```papx\nP\n```\n```file-after a.txt\nQ\n```\n```file-after A.TXT\nR\n```\n```status\n0\n```\n",
            "given twice",
        ),
        (
            "```papx\nP\n```\n```file a.txt\nQ\n```\n```file-after A.txt\nR\n```\n```status\n0\n```\n",
            "differ only in letter case",
        ),
        (
            "```papx\nP\n```\n```command\npappaya check other.papx\n```\n```status\n0\n```\n",
            "a ```command block holds exactly",
        ),
        (
            "```papx\nP\n```\n```command\npappaya check example.papx other.papx\n```\n```status\n0\n```\n",
            "a ```command block holds exactly",
        ),
        (
            "```papx\nP\n```\n```command\npappaya run example.papx\n```\n```status\n0\n```\n",
            "a ```command block holds exactly",
        ),
        (
            "```papx\nP\n```\n```command\npappaya check --help example.papx\n```\n```status\n0\n```\n",
            "a ```command block holds exactly",
        ),
        (
            "```papx\nP\n```\n```command\npappaya check  example.papx\n```\n```status\n0\n```\n",
            "a ```command block holds exactly",
        ),
        (
            "```papx\nP\n```\n```command\npappaya check example.papx\npappaya check example.papx\n```\n```status\n0\n```\n",
            "a ```command block holds exactly",
        ),
        (
            "```papx\nP\n```\n```command\npappaya check example.papx\n```\n```args\na\n```\n```status\n3\n```\n",
            "takes no arguments",
        ),
        (
            "```papx\nP\n```\n```command\npappaya check example.papx\n```\n```stdin\na\n```\n```status\n3\n```\n",
            "reads no standard input",
        ),
        (
            "```pap\nSay 1.\n```\n```command\npappaya explain example.pap\n```\n```args\na\n```\n```status\n0\n```\n",
            "takes no arguments",
        ),
        (
            "```pap\nSay 1.\n```\n```command\npappaya explain example.pap\n```\n```stdin\na\n```\n```status\n0\n```\n",
            "reads no standard input",
        ),
        (
            "```papx\nfunction main(fs: Fs) {\n    write_file(fs, \"../a.txt\", \"x\");\n}\n```\n```status\n0\n```\n",
            "holds the string \"../a.txt\"",
        ),
        (
            "```papx\nfunction main(fs: Fs) {\n    write_file(fs, \"a\\\\b.txt\", \"x\");\n}\n```\n```status\n0\n```\n",
            "holds the string \"a\\\\b.txt\"",
        ),
        (
            "```papx\nfunction main(fs: Fs) {\n    let half = 4 / 2;\n}\n```\n```status\n0\n```\n",
            "holds `/` in its own text",
        ),
        (
            "```papx\nfunction main(fs: Fs, args: List[String]) {\n}\n```\n```args\n/tmp\n```\n```status\n0\n```\n",
            "holds `/` or `\\` in an argument",
        ),
        (
            "```papx\nfunction main(fs: Fs, input: Stdin) {\n}\n```\n```stdin\n/tmp\n```\n```status\n0\n```\n",
            "holds `/` or `\\` in its input",
        ),
        (
            "```papx\nfunction main(fs: Fs) {\n}\n```\n```file a.txt\nC:\\x\n```\n```status\n0\n```\n",
            "holds `/` or `\\` in a file it is given",
        ),
        (
            "```papx\nfunction main(fs: Fs) {\n    write_file(fs, \".\", \"x\");\n}\n```\n```status\n0\n```\n",
            "holds the string \".\"",
        ),
        (
            "```papx\nfunction main(fs: Fs) -> Result[Unit, IoError] {\n    match write_file(fs, \"..\", \"x\") {\n        Ok(()) => { }\n        Err(_) => { }\n    }\n    return Ok(());\n}\n```\n```status\n0\n```\n",
            "holds the string \"..\"",
        ),
        (
            "```papx\nfunction main(fs: Fs, input: Stdin) {\n}\n```\n```stdin\nup ..\n```\n```status\n0\n```\n",
            "names `.` or `..` in its input",
        ),
    ];
    assert!(examples("page", valid).is_ok());
    let ruled = format!("# Example\n\n---\nShort introduction.\n\n---\n\n{valid}");
    let found = examples("page", &ruled).expect("two rules mid-page are not front matter");
    assert_eq!((found.len(), found[0].status), (1, Some(0)));
    let hidden = examples("coming-later.md", "\u{feff}```papx\nfunction main() {}\n")
        .expect_err("a leading byte order mark is refused on a page with no runs");
    assert!(hidden.contains("a byte order mark (U+FEFF)"), "{hidden}");
    let crlf = "```papx\r\nfunction main() {}\r\n```\r\n```status\r\n0\r\n```\r\n";
    let found = examples("page", crlf).expect("a CRLF page");
    assert_eq!((found.len(), found[0].status), (1, Some(0)));
    for ending in ["\u{2007}", "\t"] {
        let page =
            format!("```papx\nP\n```\n```stdout no-newline\nhi{ending}\n```\n```status\n0\n```\n");
        assert_eq!(
            examples("page", &page).expect_err("a line ending in white space"),
            format!("page: line 5: {TRAILING_SPACE}")
        );
    }
    let inner = "```papx\nP\n```\n```stdout\nh\ti \u{2007}j\n```\n```status\n0\n```\n";
    let found = examples("page", inner).expect("white space inside a line");
    assert_eq!(found[0].stdout.as_deref(), Some("h\ti \u{2007}j\n"));
    let content = "\tone\r\n    two\r\na &amp; b\r\nc \\* d\r\n";
    let page = format!(
        "e \\* f\r\n\r\n```papx\r\nP\r\n```\r\n```stdout\r\n{content}```\r\n```status\r\n0\r\n```\r\n"
    );
    let found =
        examples("page", &page).expect("a CRLF page with tabs, spaces, an entity and a backslash");
    assert_eq!(
        found[0].stdout.as_deref(),
        Some(content.replace("\r\n", "\n").as_str())
    );
    let prose: String = markdown_events(&page)
        .take_while(|(event, _)| !matches!(event, Mark::Start(Tag::CodeBlock(_))))
        .filter_map(|(event, _)| match event {
            Mark::Text(text) => Some(text.into_string()),
            _ => None,
        })
        .collect();
    assert_eq!(prose, "e * f");
    let named = "```papx\nP\n```\n```file a.txt no-newline\nx\n```\n```status\n0\n```\n";
    assert_eq!(
        examples("page", named)
            .expect("a named file")
            .remove(0)
            .files,
        vec![("a.txt".to_string(), "x".to_string())]
    );
    let escapes = "```papx\nfunction main(fs: Fs) {\n    write_file(fs, \"notes.txt\", \"a\\nb\\t.\\n\");\n}\n```\n```file-after notes.txt\na\nb\t.\n```\n```status\n0\n```\n";
    let accepted = examples("page", escapes).expect("escapes are not path characters");
    assert_eq!(path_problem(&accepted[0]), None);
    for (page, why) in refused {
        match examples("page", page) {
            Ok(_) => panic!("accepted:\n{page}"),
            Err(e) => assert!(
                e.contains(why),
                "refused for `{e}`, not for `{why}`:\n{page}"
            ),
        }
    }
}

const GUIDE_ROOT_LINK: &str = "/docs/guide/";
const CHAPTER_ONE_LINK: &str = "/docs/guide/01-a-first-program.md";

fn links(markdown: &str) -> Vec<String> {
    markdown_events(markdown)
        .filter_map(|(event, _)| match event {
            Mark::Start(Tag::Link { dest_url, .. }) => Some(dest_url.into_string()),
            _ => None,
        })
        .collect()
}

fn guide_target(link: &str, inside_guide: bool) -> Option<&str> {
    let target = link.split('#').next().unwrap_or_default();
    match target.strip_prefix(GUIDE_ROOT_LINK) {
        Some(name) => Some(name),
        None if inside_guide && !target.is_empty() && !target.contains([':', '/']) => Some(target),
        None => None,
    }
}

fn guide_link_problems(
    page: &str,
    markdown: &str,
    inside_guide: bool,
    discovered: &[&str],
) -> Vec<String> {
    links(markdown)
        .iter()
        .filter_map(|link| guide_target(link, inside_guide).map(|name| (link, name)))
        .filter(|(_, name)| !discovered.contains(name))
        .map(|(link, _)| format!("{page} links to `{link}`, a page the guide test does not read"))
        .collect()
}

fn entry_page_problems(readme: &str, guide_readme: &str, discovered: &[&str]) -> Vec<String> {
    let mut problems = guide_link_problems("README.md", readme, false, discovered);
    problems.extend(guide_link_problems(
        "docs/guide/README.md",
        guide_readme,
        true,
        discovered,
    ));
    if !links(readme).iter().any(|link| link == CHAPTER_ONE_LINK) {
        problems.push(format!(
            "README.md does not link chapter 1, `{CHAPTER_ONE_LINK}`"
        ));
    }
    problems
}

#[test]
fn every_link_from_the_entry_pages_into_the_guide_reaches_a_page_the_test_reads() {
    let pages = guide_pages();
    let discovered: Vec<&str> = pages.iter().map(|(page, _)| page_name(page)).collect();
    let readme = read(&repo_root().join("README.md"));
    let guide_readme = read(&repo_root().join(GUIDE).join("README.md"));
    let problems = entry_page_problems(&readme, &guide_readme, &discovered);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    for (readme, guide_readme) in [
        (
            format!("{readme}\n[Gone](/docs/guide/15-gone.md)\n"),
            guide_readme.clone(),
        ),
        (
            format!("{readme}\n[Probe](/docs/guide/14-probe.markdown#top)\n"),
            guide_readme.clone(),
        ),
        (
            readme.clone(),
            format!("{guide_readme}\n[Gone](15-gone.md)\n"),
        ),
        (
            readme.clone(),
            format!("{guide_readme}\n[Gone](/docs/guide/15-gone.md#x)\n"),
        ),
        (
            readme.replace(CHAPTER_ONE_LINK, "/docs/guide/README.md"),
            guide_readme.clone(),
        ),
    ] {
        assert!(!entry_page_problems(&readme, &guide_readme, &discovered).is_empty());
    }
    let elsewhere =
        "[Spec](/spec/pappaya-v0.md) [Site](https://example.com/a.md) [Up](#chapters)\n";
    assert!(guide_link_problems("page", elsewhere, true, &discovered).is_empty());
}

const STDIN_ARGS_AND_FILES: &str = "Read a line and call it the name.\nRead the file \"in.txt\" and call it the text.\nWrite the text to the file \"out.txt\".\nSay the name.\nFor each word in the arguments:\n1. Say the word.\n";

fn named_build_page(written: &str) -> String {
    english_page(
        STDIN_ARGS_AND_FILES,
        &format!(
            "```command\npappaya build example.pap -o adder\n```\n```stdin\nAnn\n```\n```args\none\ntwo\n```\n```file in.txt\nkept\n```\n```stdout\nAnn\none\ntwo\n```\n```file-after out.txt\n{written}\n```\n```status\n0\n```\n"
        ),
    )
}

#[test]
fn a_build_named_with_o_runs_its_binary_in_its_own_folder_with_input_arguments_and_files() {
    assert_eq!(
        probe_problems(&named_build_page("kept")),
        Vec::<String>::new()
    );
    let problems = probe_problems(&named_build_page("lost"));
    let mut failed = vec!["./adder one two", "pappaya run example.pap one two"];
    if cfg!(unix) {
        failed.push("env -i ./adder one two");
    }
    assert_eq!(steps_of(&problems), BTreeSet::from_iter(failed));
    assert!(
        problems
            .iter()
            .all(|p| p.contains("file out.txt: the ```file-after out.txt block at")),
        "{problems:?}"
    );
}

fn english_example(program: &str) -> Example {
    Example {
        language: Language::English,
        ..program_only(program)
    }
}

#[cfg(unix)]
#[test]
fn a_binary_is_run_only_as_the_one_new_regular_file_beside_unchanged_inputs() {
    let example = english_example(&chapter_one("sum.pap"));
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    let folder = workspace.folder();
    place_example(&example, folder).expect("the program");
    let launch = |folder: &Path| {
        let left = left_in(folder, &given_folder(&example), LIMITS.files).expect("the folder");
        launchable(&example, folder, "adder", &left)
    };
    std::os::unix::fs::symlink("/bin/sh", folder.join("adder")).expect("a link");
    assert_eq!(
        launch(folder),
        Err("`adder` is not a regular file, so it is not run".to_string())
    );
    fs::remove_file(folder.join("adder")).expect("the link goes");
    put(folder, "adder", b"a binary");
    assert_eq!(launch(folder), Ok(()));
    put(folder, "extra", b"more");
    assert!(
        launch(folder)
            .expect_err("two new files")
            .contains("not only `adder`")
    );
    fs::remove_file(folder.join("extra")).expect("the extra goes");
    put(folder, ENGLISH_FILE, b"changed");
    assert_eq!(
        launch(folder),
        Err("the build changed or removed `example.pap`, so nothing is run".to_string())
    );
}

#[cfg(unix)]
#[test]
fn the_clean_step_runs_the_binary_alone_outside_the_checkout_with_only_home_tmpdir_and_its_own_path()
 {
    use std::os::unix::fs::PermissionsExt;
    const STAND_IN: &str = "#!/bin/sh\ncommand -v rustc || echo rustc=unfound\ncommand -v pappaya || echo pappaya=unfound\nfor tool in \"$PATH\"/*; do echo \"tool=${tool##*/}\"; done\nexec /usr/bin/env\n";
    const SET_BY_THE_SHELL: [&str; 4] = ["PWD", "OLDPWD", "SHLVL", "_"];
    const FOLDERS: [&str; 3] = ["HOME", "TMPDIR", "PATH"];
    assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    let stand_in = workspace.folder().join("stand-in");
    put(workspace.folder(), "stand-in", STAND_IN.as_bytes());
    fs::set_permissions(&stand_in, fs::Permissions::from_mode(0o755)).expect("an executable");
    let example = english_example(&chapter_one("sum.pap"));
    let (ran, left) = clean_step(
        &example,
        &stand_in,
        "adder",
        Reading::AllBut("adder"),
        LIMITS,
    )
    .expect("the stand-in binary runs");
    assert_eq!(
        (
            ran.ending,
            String::from_utf8_lossy(&ran.stderr).into_owned()
        ),
        (Ending::Exited(Some(0)), String::new())
    );
    assert_eq!(left, Folder::from([("adder".to_string(), Vec::new())]));
    let printed = String::from_utf8(ran.stdout).expect("text");
    let mut settings: Vec<(&str, &str)> = printed
        .lines()
        .map(|line| line.split_once('=').expect("NAME=value"))
        .filter(|(name, _)| !SET_BY_THE_SHELL.contains(name))
        .collect();
    settings.sort();
    let checkout = repo_root().canonicalize().expect("the checkout");
    let folders: BTreeSet<&str> = settings
        .iter()
        .filter(|(name, _)| FOLDERS.contains(name))
        .map(|(_, folder)| *folder)
        .collect();
    assert_eq!(folders.len(), FOLDERS.len(), "{printed}");
    for folder in &folders {
        let folder = Path::new(folder);
        assert!(
            folder.is_absolute() && !folder.starts_with(&checkout),
            "{printed}"
        );
    }
    assert_eq!(
        settings
            .iter()
            .filter(|(name, _)| !FOLDERS.contains(name))
            .copied()
            .collect::<Vec<_>>(),
        [("pappaya", "unfound"), ("rustc", "unfound"), ("tool", "sh")],
        "{printed}"
    );
}

#[cfg(unix)]
#[test]
fn a_clean_run_ending_as_a_refused_start_is_reported_with_its_status_after_one_start() {
    use std::os::unix::fs::PermissionsExt;
    const CANNOT_START: i32 = 126;
    let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
    let starts = workspace.folder().join("starts");
    let stand_in = workspace.folder().join("stand-in");
    let script = format!(
        "#!/bin/sh\nprintf 'start\\n' >> '{}'\nexit {CANNOT_START}\n",
        starts.display()
    );
    put(workspace.folder(), "stand-in", script.as_bytes());
    fs::set_permissions(&stand_in, fs::Permissions::from_mode(0o755)).expect("an executable");
    let example = english_example(&chapter_one("sum.pap"));
    let (ran, left) = clean_step(
        &example,
        &stand_in,
        "adder",
        Reading::AllBut("adder"),
        LIMITS,
    )
    .expect("the clean step reports the run");
    assert_eq!(
        (ran.ending, left, read(&starts)),
        (
            Ending::Exited(Some(CANNOT_START)),
            Folder::from([("adder".to_string(), Vec::new())]),
            "start\n".to_string()
        )
    );
}

const READS_ITS_OWN_FILE: &str =
    "Read the file \"example.pap\" and call it the text.\nSay the text.\n";

#[test]
fn a_binary_a_command_block_builds_runs_again_alone_in_a_clean_folder_held_to_the_blocks() {
    let printed = format!("{READS_ITS_OWN_FILE}\n");
    for command in [
        "pappaya build example.pap",
        "pappaya build example.pap -o adder",
    ] {
        let page = english_page(
            READS_ITS_OWN_FILE,
            &format!("```command\n{command}\n```\n```stdout\n{printed}```\n```status\n0\n```\n"),
        );
        let binary = binary_name(&words_of(&command.split(' ').skip(1).collect::<Vec<_>>()));
        let problems = probe_problems(&page);
        let clean = format!("env -i ./{binary}");
        let expected = match cfg!(unix) {
            true => BTreeSet::from([clean.as_str()]),
            false => BTreeSet::new(),
        };
        assert_eq!(steps_of(&problems), expected, "{problems:?}");
    }
    let unbuilt = english_page(
        READS_ITS_OWN_FILE,
        &format!("```stdout\n{printed}```\n```status\n0\n```\n"),
    );
    assert_eq!(probe_problems(&unbuilt), Vec::<String>::new());
}

const SECOND_PAGE: &str = "02-building-a-binary.md";

#[test]
fn the_second_page_builds_the_chapter_one_sum_into_adder_and_into_example() {
    let page = format!("{GUIDE}/{SECOND_PAGE}");
    let found = examples(&page, &read(&repo_root().join(&page))).unwrap_or_else(|e| panic!("{e}"));
    let sum = chapter_one("sum.pap");
    let printed = joined(&expected("sum.expect", "output"));
    let accepted = Some(expected_status("sum.expect"));
    assert_eq!(
        found
            .iter()
            .map(|example| (
                example.language,
                example.program.as_str(),
                example.command.clone(),
                example.stdout.as_deref(),
                example.stderr.as_deref(),
                example.status,
                hands_on_its_binary(example),
            ))
            .collect::<Vec<_>>(),
        [
            (
                Language::English,
                sum.as_str(),
                pappaya_words("build example.pap -o adder"),
                Some(printed.as_str()),
                None,
                accepted,
                cfg!(unix),
            ),
            (
                Language::English,
                sum.as_str(),
                pappaya_words("build example.pap"),
                Some(printed.as_str()),
                None,
                accepted,
                cfg!(unix),
            ),
        ]
    );
    assert_eq!(
        found
            .iter()
            .map(|example| binary_name(example.command.as_deref().unwrap_or_default()))
            .collect::<Vec<_>>(),
        [
            "adder".to_string(),
            format!("example{}", std::env::consts::EXE_SUFFIX)
        ]
    );
}

const THIRD_PAGE: &str = "03-values-and-names.md";

fn english_case(name: &str) -> String {
    read(&repo_root().join(ENGLISH_CASES).join(name))
}

const CORE_ON_STANDARD_ERROR: &str = "E15";

fn code_and_rule(heading: &str) -> &str {
    heading.split_once(" at ").map_or(heading, |(code, _)| code)
}

fn first_line(text: Option<&str>) -> Option<&str> {
    text.and_then(|said| said.lines().next())
}

#[test]
fn the_third_page_keeps_let_names_changes_start_names_and_refuses_three_names_in_english_alone() {
    let page = format!("{GUIDE}/{THIRD_PAGE}");
    let markdown = read(&repo_root().join(&page));
    assert!(!markdown.contains(".papx"));
    let found = examples(&page, &markdown).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        found
            .iter()
            .all(|example| example.language == Language::English && example.english.is_empty())
    );
    let fruit = found[0].program.as_str();
    let sentences: Vec<&str> = fruit.lines().collect();
    assert!(
        sentences.iter().any(|s| s.starts_with("Let the ")),
        "{fruit}"
    );
    assert!(sentences.contains(&"Start the total at 0."), "{fruit}");
    assert!(
        sentences
            .iter()
            .any(|s| s.starts_with("Add ") && s.ends_with(" to the total.")),
        "{fruit}"
    );
    assert_eq!(sentences.last(), Some(&"Say the total."));
    let score = "Start the score at 10.\nSet the score to 25.\nSay the score.\n";
    let set_a_let = english_case("e8-set-a-let.pap");
    let set_case_heading = case_lines(&english_case("e8-set-a-let.expect"), "diagnostic")
        .concat()
        .replace("e8-set-a-let.pap", ENGLISH_FILE);
    let set_heading =
        set_case_heading.replacen(code_and_rule(&set_case_heading), CORE_ON_STANDARD_ERROR, 1);
    let set_message = case_lines(&english_case("e8-set-a-let.expect"), "message").concat();
    let reserved = "Let the price to pay be 5.\nSay the price to pay.\n";
    let reserved_case = case_lines(
        &english_case("e4-joining-word-in-name.expect"),
        "diagnostic",
    )
    .concat();
    let reserved_heading = format!(
        "{} at example.pap, sentence 1 (example.pap:1:1): Let the price to pay be 5.",
        code_and_rule(&reserved_case)
    );
    let misspelt = fruit.replace("Say the total.", "Say the totl.");
    let unknown_heading = format!(
        "G0005 (E4) at example.pap, sentence {last} (example.pap:{last}:1): Say the totl.",
        last = sentences.len()
    );
    let check = pappaya_words("check example.pap");
    assert_eq!(
        found
            .iter()
            .map(|example| (
                example.program.as_str(),
                example.command.clone(),
                example.stdout.as_deref(),
                first_line(example.stderr.as_deref()),
                example.status,
                hands_on_its_binary(example),
            ))
            .collect::<Vec<_>>(),
        [
            (
                fruit,
                pappaya_words("run example.pap"),
                Some("12\n"),
                None,
                Some(0),
                false
            ),
            (score, None, Some("25\n"), None, Some(0), false),
            (
                fruit,
                pappaya_words("explain example.pap"),
                Some(fruit),
                None,
                Some(0),
                false
            ),
            (
                fruit,
                pappaya_words("build example.pap"),
                Some("12\n"),
                None,
                Some(0),
                cfg!(unix)
            ),
            (
                set_a_let.as_str(),
                check.clone(),
                None,
                Some(set_heading.as_str()),
                Some(REFUSED),
                false
            ),
            (
                reserved,
                check.clone(),
                None,
                Some(reserved_heading.as_str()),
                Some(REFUSED),
                false
            ),
            (
                misspelt.as_str(),
                check,
                None,
                Some(unknown_heading.as_str()),
                Some(REFUSED),
                false
            ),
        ]
    );
    assert_eq!(code_and_rule(&set_case_heading), "E0200 (R4)");
    assert_eq!(code_and_rule(&set_heading), CORE_ON_STANDARD_ERROR);
    assert_eq!(code_and_rule(&reserved_heading), "G0003 (E5)");
    assert_eq!(
        found[4]
            .stderr
            .as_deref()
            .and_then(|said| said.lines().nth(1)),
        Some(format!("  {set_message}").as_str())
    );
}

const FOURTH_PAGE: &str = "04-if-and-otherwise.md";

fn pass_mark(score: i32) -> String {
    format!(
        "Let the score be {score}.\nIf the score is at least 50 (50 is included), say \"pass\".\nOtherwise, say \"fail\".\n"
    )
}

#[test]
fn the_fourth_page_passes_from_fifty_says_the_boundary_back_nests_otherwise_and_refuses_one_after_a_heading()
 {
    let page = format!("{GUIDE}/{FOURTH_PAGE}");
    let markdown = read(&repo_root().join(&page));
    assert!(!markdown.contains(".papx"));
    let found = examples(&page, &markdown).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        found
            .iter()
            .all(|example| example.language == Language::English && example.english.is_empty())
    );
    let (below, on_the_mark, above) = (pass_mark(49), pass_mark(50), pass_mark(51));
    let one_line = "Let the score be 50.\nIf the score is at least 50, say \"pass\". Otherwise, say \"fail\".\n";
    let nested = english_case("e3-numbered-otherwise.pap");
    let nested_output = joined(&case_lines(
        &english_case("e3-numbered-otherwise.expect"),
        "output",
    ));
    let heading_case = english_case("e8-heading-ends-an-if-before-its-otherwise.expect");
    let heading_message = case_lines(&heading_case, "message").concat();
    let after_heading = "Let the score be 49.\nIf the score is at least 50 (50 is included):\n1. Say \"pass\".\n# Results\nOtherwise:\n1. Say \"fail\".\n";
    let refusal = format!(
        "{} at chapter Results, sentence 1 (example.pap:5:1): Otherwise:",
        code_and_rule(&case_lines(&heading_case, "diagnostic").concat())
    );
    assert_eq!(
        found
            .iter()
            .map(|example| (
                example.program.as_str(),
                example.command.clone(),
                example.stdout.as_deref(),
                first_line(example.stderr.as_deref()),
                example.status,
            ))
            .collect::<Vec<_>>(),
        [
            (
                below.as_str(),
                pappaya_words("run example.pap"),
                Some("fail\n"),
                None,
                Some(0)
            ),
            (on_the_mark.as_str(), None, Some("pass\n"), None, Some(0)),
            (above.as_str(), None, Some("pass\n"), None, Some(0)),
            (
                one_line,
                pappaya_words("explain example.pap"),
                Some(on_the_mark.as_str()),
                None,
                Some(0)
            ),
            (
                nested.as_str(),
                None,
                Some(nested_output.as_str()),
                None,
                Some(0)
            ),
            (
                after_heading,
                pappaya_words("check example.pap"),
                None,
                Some(refusal.as_str()),
                Some(REFUSED)
            ),
        ]
    );
    assert_eq!(nested_output, "more\n");
    assert_eq!(code_and_rule(&refusal), "G0007 (E3)");
    assert_eq!(
        found[5]
            .stderr
            .as_deref()
            .and_then(|said| said.lines().nth(1)),
        Some(format!("  {heading_message}").as_str())
    );
}

const FIFTH_PAGE: &str = "05-loops.md";

fn case_part(name: &str, key: &str) -> String {
    joined(&case_lines(&english_case(&format!("{name}.expect")), key))
}

#[test]
fn the_fifth_page_counts_both_ends_runs_an_empty_counting_counts_four_words_and_ends_a_while() {
    let page = format!("{GUIDE}/{FIFTH_PAGE}");
    let markdown = read(&repo_root().join(&page));
    assert!(!markdown.contains(".papx"));
    let found = examples(&page, &markdown).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        found
            .iter()
            .all(|example| example.language == Language::English && example.english.is_empty())
    );
    let counting = english_case("e8-counting.pap");
    let ends_once = english_case("e8-counting-ends-once.pap");
    let empty = english_case("e8-counting-empty.pap");
    let words = "Let the words be a list of \"red\", \"green\", \"blue\" and \"gold\".\nStart the count at 0.\nFor each word in the words:\n1. Add 1 to the count.\nSay the count.\n";
    let three_passes = "Start the count at 1.\nWhile the count is at most 3 (3 is included):\n1. Say the count.\n2. Add 1 to the count.\n";
    let (counted, counting_said) = (
        case_part("e8-counting", "output"),
        case_part("e8-counting", "says"),
    );
    let (once_output, empty_output, empty_said) = (
        case_part("e8-counting-ends-once", "output"),
        case_part("e8-counting-empty", "output"),
        case_part("e8-counting-empty", "says"),
    );
    let explain = pappaya_words("explain example.pap");
    assert_eq!(
        found
            .iter()
            .map(|example| (
                example.program.as_str(),
                example.command.clone(),
                example.stdout.as_deref(),
                example.stderr.as_deref(),
                example.status,
            ))
            .collect::<Vec<_>>(),
        [
            (
                counting.as_str(),
                pappaya_words("run example.pap"),
                Some(counted.as_str()),
                None,
                Some(0)
            ),
            (
                counting.as_str(),
                explain.clone(),
                Some(counting_said.as_str()),
                None,
                Some(0)
            ),
            (
                ends_once.as_str(),
                None,
                Some(once_output.as_str()),
                None,
                Some(0)
            ),
            (
                empty.as_str(),
                None,
                Some(empty_output.as_str()),
                None,
                Some(0)
            ),
            (
                empty.as_str(),
                explain,
                Some(empty_said.as_str()),
                None,
                Some(0)
            ),
            (words, None, Some("4\n"), None, Some(0)),
            (three_passes, None, Some("1\n2\n3\n"), None, Some(0)),
        ]
    );
    assert_eq!(counting, "For each n from 1 to 3, say n.\n");
    assert_eq!(counted, "1\n2\n3\n");
    assert_eq!(
        counting_said,
        "For each n from 1 to 3 (both ends included and worked out once), say n.\n"
    );
    assert_eq!(once_output, "6\n");
    assert_eq!(empty_output, "done\n");
    assert_eq!(
        first_line(Some(&empty_said)),
        Some("For each n from 3 to 1 (nothing runs because 3 is more than 1), say \"never\".")
    );
    assert!(found.iter().all(|example| {
        let program = example.program.to_lowercase();
        !program.contains("break") && !program.contains("continue")
    }));
}

#[test]
fn a_json_refusal_passes_with_its_report_and_fails_when_the_report_drifts() {
    let refused = chapter_one("sum-refused.pap");
    let ran = checked_with(&["check", "--json", ENGLISH_FILE], &refused);
    let report = String::from_utf8(ran.stdout).expect("text");
    for field in ["\"code\":\"G0005\"", "\"line\":3", "\"col\":1"] {
        assert!(report.contains(field) && report.ends_with('\n'), "{report}");
    }
    let page = |report: &str| {
        english_page(
            &refused,
            &format!(
                "```command\npappaya check --json example.pap\n```\n```stdout\n{report}```\n```status\n3\n```\n"
            ),
        )
    };
    assert_eq!(probe_problems(&page(&report)), Vec::<String>::new());
    let drifted = report.replacen("G0005", "G0006", 1);
    assert_eq!(
        steps_of(&probe_problems(&page(&drifted))),
        BTreeSet::from(["pappaya check --json example.pap"])
    );
}

fn first_example(page: &str) -> Example {
    examples("page", page)
        .expect("a well-formed page")
        .remove(0)
}

#[test]
fn under_check_json_run_and_build_are_held_to_the_plain_refusal() {
    let refused = chapter_one("sum-refused.pap");
    let example = first_example(&english_page(
        &refused,
        "```command\npappaya check --json example.pap\n```\n```stdout\n{}\n```\n```status\n3\n```\n",
    ));
    let blocks = wanted_of(&example);
    let plain = checked_with(&["check", ENGLISH_FILE], &refused);
    let drift = |ran: &Ran| Ran {
        ending: ran.ending.clone(),
        stdout: ran.stdout.clone(),
        stderr: String::from_utf8_lossy(&ran.stderr)
            .replacen("totl.", "totl,", 1)
            .into_bytes(),
    };
    let ran: Outcome = Ok((drift(&plain), given_folder(&example)));
    let built: Outcome = Ok((drift(&plain), given_folder(&example)));
    let checked: Outcome = Ok((plain, given_folder(&example)));
    let reference = reference_of(&example, &blocks, &checked, &ran).expect("plain check's refusal");
    let build_words = words_of(&["build", ENGLISH_FILE]);
    let problems = [
        run_held_to(&example, &reference, &ran, LIMITS),
        build_held_to(&example, &reference, &build_words, &built, LIMITS),
    ]
    .concat();
    assert_eq!(
        steps_of(&problems),
        BTreeSet::from(["pappaya build example.pap", "pappaya run example.pap"])
    );
}

#[test]
fn a_check_command_compares_the_bytes_of_every_file_both_runs_leave() {
    let example = first_example(&english_page(
        &chapter_one("sum.pap"),
        "```command\npappaya check example.pap\n```\n```status\n0\n```\n",
    ));
    let blocks = wanted_of(&example);
    let binary = binary_name(&written_or(&example, "build"));
    let leaving = |text: &str, beside: &[&str]| {
        let workspace = Workspace::create_in(&std::env::temp_dir()).expect("a fresh folder");
        place_example(&example, workspace.folder()).expect("the program");
        put(workspace.folder(), "out.txt", text.as_bytes());
        for name in beside {
            put(workspace.folder(), name, b"a binary");
        }
        workspace
    };
    let run_folder = leaving("a", &[]);
    let run_left = left_in(
        run_folder.folder(),
        reading_of(&example, &blocks),
        LIMITS.files,
    )
    .expect("the run's folder");
    let ran: Outcome = Ok((exited_cleanly(), run_left));
    let checked: Outcome = Ok((exited_cleanly(), given_folder(&example)));
    let reference = reference_of(&example, &blocks, &checked, &ran).expect("the run");
    let binary_folder = leaving("b", &[&binary]);
    let binary_left = left_in(
        binary_folder.folder(),
        after_of(&example, &reference, &binary),
        LIMITS.files,
    )
    .expect("the binary's folder");
    let problems = binary_held_to(
        &example,
        &reference,
        &binary,
        &Ok((exited_cleanly(), binary_left)),
        LIMITS,
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0]
            .contains("file out.txt: `pappaya run example.pap` says\na--- the program left\nb---"),
        "{problems:?}"
    );
}

#[test]
fn file_screening_reads_the_parsed_english_with_its_strings_decoded() {
    let escaped = english_page(
        "Say \"a\\nb\".\nWrite \"x\" to the file \"out.txt\".\n",
        "```stdout\na\nb\n```\n```file-after out.txt no-newline\nx\n```\n```status\n0\n```\n",
    );
    assert!(examples("page", &escaped).is_ok());
    for written in ["the file", "THE  FILE"] {
        let page = english_page(
            &format!("Write \"x\" to {written} \"../up.txt\".\n"),
            "```status\n0\n```\n",
        );
        let refused = examples("page", &page).expect_err("a path outside the folder");
        assert!(
            refused.contains("holds the string \"../up.txt\""),
            "{written}: {refused}"
        );
    }
    let strict_data = "```papx\nP\n```\n```file example.pap\nx\n```\n```status\n0\n```\n";
    assert_eq!(
        examples("page", strict_data)
            .expect("data named example.pap")
            .len(),
        1
    );
    let own = english_page(
        &chapter_one("sum.pap"),
        "```file example.pap\nx\n```\n```status\n0\n```\n",
    );
    assert!(
        examples("page", &own)
            .expect_err("the program's own name")
            .contains("the program's own file"),
    );
}

fn english_chapter(name: &str) -> Vec<Example> {
    let page = format!("{GUIDE}/{name}.md");
    let markdown = read(&repo_root().join(&page));
    let found = examples(&page, &markdown).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        found
            .iter()
            .all(|example| example.language == Language::English)
    );
    found
}

#[test]
fn chapters_six_to_eleven_pin_every_explanation_and_the_stage_each_program_reaches() {
    for (name, statuses) in [
        ("06-functions", &[0, 0, 3, 3][..]),
        ("07-records-and-choices", &[0, 3, 0, 0]),
        ("08-lists", &[0, 0, 0, 0, 2]),
        ("09-input-and-output", &[0, 1, 0]),
        ("10-files", &[0, 0, 1, 0, 3]),
        ("11-errors", &[0, 1, 3, 3, 2, 3]),
    ] {
        let found = english_chapter(name);
        assert_eq!(
            found.iter().map(|e| e.status.unwrap()).collect::<Vec<_>>(),
            statuses,
            "{name}"
        );
        for (index, example) in found.iter().enumerate() {
            if refused(example) {
                continue;
            }
            let expected = match (name, index) {
                ("08-lists", 1 | 2) => {
                    "Let the prices be a list of 3, 5 and 7.\nSay the item at position 1 in the prices (counting from 0).\n"
                }
                ("08-lists", 3) => {
                    "Let the prices be a list of 3, 5 and 7.\nStart the copy at the prices.\nSet the item at position 0 in the copy (counting from 0) to 9.\nSay the item at position 0 in the prices (counting from 0).\nSay the item at position 0 in the copy (counting from 0).\n"
                }
                ("08-lists", 4) => {
                    "Let the prices be a list of 3, 5 and 7.\nSay the item at position 3 in the prices (counting from 0).\n"
                }
                _ => &example.program,
            };
            let (ran, _) = pappaya_step(
                example,
                &words_of(&["explain", ENGLISH_FILE]),
                None,
                Reading::Everything,
                LIMITS,
            )
            .unwrap();
            assert_eq!(ran.ending, Ending::Exited(Some(0)), "{}", example.location);
            assert_eq!(
                String::from_utf8(ran.stdout).unwrap(),
                expected,
                "{}",
                example.location
            );
        }
    }
}

#[test]
fn the_english_refusals_preserve_the_underlying_rule_and_the_offending_sentence() {
    for (chapter, index, code, rule, line) in [
        ("06-functions", 3, "E0100", "R1", 3),
        ("07-records-and-choices", 1, "E0105", "R7", 11),
        ("10-files", 4, "E0204", "R10", 2),
    ] {
        let example = &english_chapter(chapter)[index];
        let (ran, _) = pappaya_step(
            example,
            &words_of(&["check", "--json", ENGLISH_FILE]),
            None,
            Reading::Everything,
            LIMITS,
        )
        .unwrap();
        assert_eq!(ran.ending, Ending::Exited(Some(REFUSED)));
        let report: serde_json::Value = serde_json::from_slice(&ran.stdout).unwrap();
        let refusal = &report["refusals"][0];
        assert_eq!(refusal["code"], code);
        assert_eq!(refusal["rule"], rule);
        assert_eq!(refusal["line"], line);
        assert_eq!(
            refusal["sentence"],
            example.program.lines().nth(line - 1).unwrap()
        );
        assert_eq!(
            refusal["message"],
            example
                .stderr
                .as_deref()
                .unwrap()
                .lines()
                .nth(1)
                .unwrap()
                .trim()
        );
    }
}

#[test]
fn the_trace_shows_the_prompt_before_the_answer_and_owns_all_three_streams() {
    let name = "09-input-and-output";
    let page = format!("{GUIDE}/{name}.md");
    let source = read(&repo_root().join(&page));
    let first = &english_chapter(name)[0];
    assert_eq!(
        first.trace,
        [Answer {
            stdout_before: b"Name?\n".len(),
            stderr_before: 0,
            line: "Bo\n".to_string(),
        }]
    );
    assert_eq!(first.stdout.as_deref(), Some("Name?\nHello, Bo\n"));
    assert_eq!(first.stderr.as_deref(), Some("greeted\n"));
    let reversed = source.replace("out Name?\nin Bo", "in Bo\nout Name?");
    assert!(
        examples(&page, &reversed)
            .unwrap_err()
            .contains("prompt before")
    );
    for bad in [
        "ask Name?\nin Bo",
        "out Name?",
        "out Name?\nin Bo\n```\n```stdin\nBo",
        "out Name?\nin Bo\n```\n```stdout\nName?",
        "out Name?\nin Bo\n```\n```stderr\nerror",
    ] {
        let text = english_page(
            &first.program,
            &format!("```trace\n{bad}\n```\n```status\n0\n```\n"),
        );
        assert!(examples("page", &text).is_err(), "{bad}");
    }
}

#[test]
fn a_trace_waits_for_both_streams_at_each_turn_and_closes_the_input() {
    let program = "Ask \"Name?\" and call the answer the name.\nSay the name on standard error.\nAsk \"Day?\" and call the answer the day.\nRead the rest of the input and call it the message.\nSay the day followed by the message.\n";
    let trace = "```trace\nout Name?\nin Bo\nerr Bo\nout Day?\nin Monday\nout Monday\n```\n```status\n0\n```\n";
    let example = first_example(&english_page(program, trace));
    assert_eq!(example.trace[1].stdout_before, b"Name?\nDay?\n".len());
    assert_eq!(example.trace[1].stderr_before, b"Bo\n".len());
    assert_eq!(english_gate(&example, LIMITS), Vec::<String>::new());
    let early_error = trace.replace("in Bo\nerr Bo", "err Bo\nin Bo");
    let early = first_example(&english_page(program, &early_error));
    assert_eq!(early.stdin, example.stdin);
    assert_eq!(early.stdout, example.stdout);
    assert_eq!(early.stderr, example.stderr);
    assert_eq!(example.trace[0].stderr_before, 0);
    assert_eq!(early.trace[0].stderr_before, b"Bo\n".len());
    let limits = Limits {
        time: Duration::from_secs(1),
        ..LIMITS
    };
    let folder = Fresh::new().unwrap();
    let problem = run_example(&early, folder.folder(), limits).unwrap_err();
    assert!(
        problem.contains("waiting for the trace on stderr before answering (0 of 3 bytes)"),
        "{problem}"
    );
    for bad in [
        trace.replace("err Bo", "out Bo"),
        trace.replace("out Day?", "out Day?\nout Time?"),
    ] {
        let wrong = first_example(&english_page(program, &bad));
        let folder = Fresh::new().unwrap();
        let problem = run_example(&wrong, folder.folder(), limits).unwrap_err();
        assert!(problem.contains("trace"), "{problem}");
    }
}

#[test]
fn the_scores_file_follows_the_working_folder_even_when_the_source_has_one() {
    let chapter = english_chapter("10-files");
    let (given, missing) = (&chapter[1], &chapter[2]);
    assert_eq!(given.program, missing.program);
    let source = Fresh::new().unwrap();
    let elsewhere = Fresh::new().unwrap();
    place_example(given, source.folder()).unwrap();
    let build = written_or(given, "build");
    let built = run_in(source.folder(), pappaya(), &build, None, LIMITS).unwrap();
    assert_eq!(built.ending, Ending::Exited(Some(0)));
    let binary = binary_name(&build);
    let left = left_in(source.folder(), &given_folder(given), LIMITS.files).unwrap();
    launchable(given, source.folder(), &binary, &left).unwrap();
    assert!(source.folder().join("scores.txt").is_file());
    let program = command::colourless(Command::new(source.folder().join(binary)));
    let ran = run_in(elsewhere.folder(), program, &[], None, LIMITS).unwrap();
    let mut wanted = wanted_of(missing);
    wanted.folder.clear();
    let after = left_in(elsewhere.folder(), Reading::Everything, LIMITS.files).unwrap();
    assert_eq!(
        differences(&wanted, &ran, &after, LIMITS),
        Vec::<String>::new()
    );
    source.untouched().unwrap();
    elsewhere.untouched().unwrap();
}
