use crate::expected::{check_output, input_text};
use crate::generate::{nested_negatives, program_of_lines, program_of_locals};
use crate::judge::{
    BATCHES, Depth, Observation, PAUSE_SECONDS, RUNS_PER_BATCH, Sized, Timing, UNTIMED_RUNS,
    check_runs, warmup_runs,
};
use crate::row::{CACHE_VARIABLE, Cache, Input, Program, Row, Unit};
use crate::runner::Bench;
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const EMPTY_FOLDER_COMMAND: &str = "empty-folder";
const RUN_MARKER: &str = ".pappaya-bench-run";
const UNKNOWN: &str = "unknown";
const HYPERFINE: &str = "hyperfine";

type Stopwatch = Box<dyn Fn() -> Duration + Send + Sync>;

struct TimedCommand {
    words: Vec<String>,
    input: Option<PathBuf>,
    warmups: usize,
}

pub struct Host {
    repo: PathBuf,
    pappaya: PathBuf,
    me: PathBuf,
    work: PathBuf,
    hyperfine: PathBuf,
    stopwatch: Stopwatch,
    built: BTreeMap<PathBuf, PathBuf>,
}

impl Host {
    pub fn new(repo: &Path, pappaya: &Path, me: &Path, scratch: &Path) -> Result<Host, String> {
        let absolute = |what: &str, given: &Path| {
            given
                .canonicalize()
                .map_err(|e| format!("cannot find {what} at {}: {e}", given.display()))
        };
        let pappaya = absolute("pappaya", pappaya)?;
        if !pappaya.is_file() {
            return Err(format!("there is no pappaya at {}", pappaya.display()));
        }
        if !me.is_absolute() {
            return Err(format!("{} is not an absolute path", me.display()));
        }
        Ok(Host {
            repo: absolute("the repository", repo)?,
            pappaya,
            me: me.to_path_buf(),
            work: new_run_folder(&absolute("the scratch folder", scratch)?)?,
            hyperfine: PathBuf::from(HYPERFINE),
            stopwatch: started_now(),
            built: BTreeMap::new(),
        })
    }

    pub fn with_hyperfine(mut self, hyperfine: &Path) -> Host {
        self.hyperfine = hyperfine.to_path_buf();
        self
    }

    pub fn with_stopwatch(
        mut self,
        stopwatch: impl Fn() -> Duration + Send + Sync + 'static,
    ) -> Host {
        self.stopwatch = Box::new(stopwatch);
        self
    }

    fn since(&self, started: Duration) -> Duration {
        (self.stopwatch)().saturating_sub(started)
    }

    pub fn work(&self) -> &Path {
        &self.work
    }

    fn shared_cache(&self) -> PathBuf {
        self.work.join("cache")
    }

    fn row_folder(&self, row: &Row) -> Result<PathBuf, String> {
        let folder = self.work.join("rows").join(row.name.replace('/', "-"));
        empty_folder(&folder)?;
        Ok(folder)
    }

    fn program_path(&self, program: &Program) -> Result<PathBuf, String> {
        match program {
            Program::File(path) => Ok(self.repo.join(path)),
            Program::Generated { lines } => {
                let file = self.work.join(format!("generated-{lines}.papx"));
                write(&file, &program_of_lines(*lines).map_err(|e| e.to_string())?)?;
                Ok(file)
            }
            Program::Locals { count } => {
                let file = self.work.join(format!("locals-{count}.papx"));
                write(&file, &program_of_locals(*count))?;
                Ok(file)
            }
            Program::Nested { .. } => Err("a nested program has two sizes".to_string()),
        }
    }

    fn binary(&mut self, program: &Path) -> Result<PathBuf, String> {
        if let Some(built) = self.built.get(program) {
            return Ok(built.clone());
        }
        let name = program
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| "program".to_string());
        let folder = self
            .work
            .join("binaries")
            .join(self.built.len().to_string());
        empty_folder(&folder)?;
        let binary = folder.join(name);
        let mut build = Command::new(&self.pappaya);
        build
            .arg("build")
            .arg(program)
            .arg("-o")
            .arg(&binary)
            .env(CACHE_VARIABLE, self.shared_cache());
        let output = run(&mut build, &self.work)?;
        if !output.status.success() {
            return Err(format!(
                "`pappaya build {}` failed: {}",
                program.display(),
                tail(&output.stderr)
            ));
        }
        self.built.insert(program.to_path_buf(), binary.clone());
        Ok(binary)
    }

    fn cache_for(&self, row: &Row, folder: &Path) -> Result<PathBuf, String> {
        match row.cache {
            Cache::Shared => Ok(self.shared_cache()),
            Cache::Cold | Cache::Warm => {
                let cache = folder.join("cache");
                empty_folder(&cache)?;
                Ok(cache)
            }
        }
    }

    fn words(&mut self, row: &Row, program: &Path, folder: &Path) -> Result<Vec<String>, String> {
        let binary = if row.unit == Unit::Bytes {
            Some(folder.join("program"))
        } else if row.uses("{binary}") {
            Some(self.binary(program)?)
        } else {
            None
        };
        let input = match &row.input {
            Input::File(path) => Some(self.repo.join(path)),
            _ => None,
        };
        let replacements: Vec<(&str, String)> = [
            ("{program}", Some(program.to_path_buf())),
            ("{binary}", binary),
            ("{input}", input),
            ("{work}", Some(folder.to_path_buf())),
        ]
        .into_iter()
        .filter_map(|(placeholder, path)| {
            path.map(|path| (placeholder, path.to_string_lossy().into_owned()))
        })
        .collect();
        Ok(row
            .command
            .iter()
            .enumerate()
            .map(|(index, word)| {
                if index == 0 && word == "pappaya" {
                    return self.pappaya.to_string_lossy().into_owned();
                }
                replacements
                    .iter()
                    .fold(word.clone(), |word, (placeholder, value)| {
                        word.replace(placeholder, value)
                    })
            })
            .collect())
    }

    fn command(&self, row: &Row, words: &[String], cache: &Path) -> Command {
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]);
        for (name, value) in &row.environment {
            command.env(name, value);
        }
        command.env(CACHE_VARIABLE, cache);
        command
    }

    fn expect_status(
        &self,
        row: &Row,
        words: &[String],
        cache: &Path,
        folder: &Path,
    ) -> Result<Duration, String> {
        let started = (self.stopwatch)();
        let output = run(&mut self.command(row, words, cache), folder)?;
        let took = self.since(started);
        match output.status.code() {
            Some(status) if status == row.status => Ok(took),
            status => Err(format!(
                "`{}` exited with {}, not {}: {}",
                words.join(" "),
                status.map_or("a signal".to_string(), |s| s.to_string()),
                row.status,
                tail(&output.stderr)
            )),
        }
    }

    fn untimed_pace(
        &self,
        row: &Row,
        words: &[String],
        cache: &Path,
        folder: &Path,
    ) -> Result<Duration, String> {
        let mut fastest = Duration::MAX;
        for _ in 0..UNTIMED_RUNS {
            empty_if_cold(row, cache)?;
            fastest = fastest.min(self.expect_status(row, words, cache, folder)?);
        }
        Ok(fastest)
    }

    fn batch(
        &self,
        row: &Row,
        timed: &TimedCommand,
        runs: usize,
        cache: &Path,
        folder: &Path,
    ) -> Result<Vec<f64>, String> {
        let export = folder.join("hyperfine.json");
        remove_stale(&export)?;
        let mut command = Command::new(&self.hyperfine);
        command
            .arg("-N")
            .arg("--warmup")
            .arg(timed.warmups.to_string())
            .arg("--runs")
            .arg(runs.to_string())
            .arg("--style")
            .arg("none")
            .arg("--export-json")
            .arg(&export);
        for (name, value) in &row.environment {
            command.env(name, value);
        }
        command.env(CACHE_VARIABLE, cache);
        if row.cache == Cache::Cold {
            command.arg("--prepare").arg(command_line(&[
                self.me.to_string_lossy().into_owned(),
                EMPTY_FOLDER_COMMAND.to_string(),
                cache.to_string_lossy().into_owned(),
            ]));
        }
        if let Some(input) = &timed.input {
            command.arg("--input").arg(input);
        }
        if row.status != 0 {
            command.arg(format!("--ignore-failure={}", row.status));
        }
        command.arg(command_line(&timed.words));
        let output = run(&mut command, folder)?;
        if !output.status.success() {
            return Err(format!("hyperfine failed: {}", tail(&output.stderr)));
        }
        let json = fs::read_to_string(&export)
            .map_err(|e| format!("cannot read hyperfine's report {}: {e}", export.display()))?;
        let times = times_from_json(&json, row.status)?;
        check_runs(&times, runs)?;
        Ok(times)
    }

    fn time_in_turn(
        &self,
        row: &Row,
        timed_commands: &[TimedCommand],
        cache: &Path,
        folder: &Path,
    ) -> Result<Vec<Timing>, String> {
        let mut taken: Vec<Vec<Vec<f64>>> = vec![Vec::new(); timed_commands.len()];
        for _ in 0..BATCHES {
            for (timed, batches) in timed_commands.iter().zip(&mut taken) {
                batches.push(self.batch(row, timed, RUNS_PER_BATCH, cache, folder)?);
            }
        }
        timed_commands
            .iter()
            .zip(&taken)
            .map(|(timed, batches)| Timing::of_batches(batches, timed.warmups))
            .collect()
    }

    fn measure_command(&mut self, row: &Row) -> Result<Observation, String> {
        let folder = self.row_folder(row)?;
        let program = self.program_path(&row.program)?;
        let words = self.words(row, &program, &folder)?;
        let cache = self.cache_for(row, &folder)?;
        if let Some(fixed) = row.timing {
            let timed = TimedCommand {
                words,
                input: None,
                warmups: fixed.warmups,
            };
            let times = self.batch(row, &timed, fixed.runs, &cache, &folder)?;
            return Ok(Observation::Command(Timing::of_batches(
                &[times],
                fixed.warmups,
            )?));
        }
        let once = self.untimed_pace(row, &words, &cache, &folder)?;
        if row.cache == Cache::Warm {
            empty_folder(&cache)?;
        }
        let timed = TimedCommand {
            words,
            input: None,
            warmups: warmup_runs(once),
        };
        let timings = self.time_in_turn(row, &[timed], &cache, &folder)?;
        Ok(Observation::Command(timings[0]))
    }

    fn measure_size(&mut self, row: &Row) -> Result<Observation, String> {
        let folder = self.row_folder(row)?;
        let program = self.program_path(&row.program)?;
        let words = self.words(row, &program, &folder)?;
        let cache = self.cache_for(row, &folder)?;
        self.expect_status(row, &words, &cache, &folder)?;
        let binary = folder.join("program");
        let bytes = fs::metadata(&binary)
            .map_err(|e| format!("cannot read {}: {e}", binary.display()))?
            .len();
        Ok(Observation::Size(bytes))
    }

    fn measure_operations(&mut self, row: &Row) -> Result<Observation, String> {
        let (Input::Lines { count, text }, Some(check)) = (&row.input, row.check) else {
            return Err("a row in ns per operation reads lines and has a check".to_string());
        };
        let folder = self.row_folder(row)?;
        let program = self.program_path(&row.program)?;
        let words = self.words(row, &program, &folder)?;
        let cache = self.cache_for(row, &folder)?;
        let mut timed_commands = Vec::new();
        for lines in [*count, count * 2] {
            let input = folder.join(format!("{lines}-lines.txt"));
            write(&input, &input_text(text, lines))?;
            let mut fastest = Duration::MAX;
            for _ in 0..UNTIMED_RUNS {
                empty_if_cold(row, &cache)?;
                let started = (self.stopwatch)();
                let output =
                    run_with_input(&mut self.command(row, &words, &cache), &folder, &input)?;
                fastest = fastest.min(self.since(started));
                if output.status.code() != Some(row.status) {
                    return Err(format!(
                        "for {lines} lines `{}` exited with {:?}: {}",
                        words.join(" "),
                        output.status.code(),
                        tail(&output.stderr)
                    ));
                }
                check_output(
                    &check,
                    text,
                    lines,
                    &String::from_utf8_lossy(&output.stdout),
                )?;
            }
            timed_commands.push(TimedCommand {
                words: words.clone(),
                input: Some(input),
                warmups: warmup_runs(fastest),
            });
        }
        let timings = self.time_in_turn(row, &timed_commands, &cache, &folder)?;
        Ok(Observation::Operation {
            lines: *count,
            single: timings[0],
            double: timings[1],
        })
    }

    fn measure_scaling(&mut self, row: &Row) -> Result<Observation, String> {
        let folder = self.row_folder(row)?;
        let program = self.program_path(&row.program)?;
        let words = self.words(row, &program, &folder)?;
        let cache = self.cache_for(row, &folder)?;
        let mut timed_commands = Vec::new();
        for size in &row.sizes {
            let sized: Vec<String> = words
                .iter()
                .map(|word| word.replace("{size}", &size.to_string()))
                .collect();
            let once = self.untimed_pace(row, &sized, &cache, &folder)?;
            timed_commands.push(TimedCommand {
                words: sized,
                input: None,
                warmups: warmup_runs(once),
            });
        }
        let timings = self.time_in_turn(row, &timed_commands, &cache, &folder)?;
        Ok(Observation::Scaling(
            row.sizes
                .iter()
                .zip(timings)
                .map(|(size, timing)| Sized {
                    size: *size,
                    timing,
                })
                .collect(),
        ))
    }

    fn measure_growth(&mut self, row: &Row) -> Result<Observation, String> {
        let Program::Nested { shallow, deep } = row.program else {
            return Err("a row in times runs a nested negatives program".to_string());
        };
        let folder = self.row_folder(row)?;
        let cache = self.cache_for(row, &folder)?;
        let mut timed_commands = Vec::new();
        for depth in [shallow, deep] {
            let program = folder.join(format!("nested-{depth}.pap"));
            write(&program, &nested_negatives(depth))?;
            let words = self.words(row, &program, &folder)?;
            let once = self.untimed_pace(row, &words, &cache, &folder)?;
            timed_commands.push(TimedCommand {
                words,
                input: None,
                warmups: warmup_runs(once),
            });
        }
        let timings = self.time_in_turn(row, &timed_commands, &cache, &folder)?;
        Ok(Observation::Growth {
            shallow: Depth {
                depth: shallow,
                timing: timings[0],
            },
            deep: Depth {
                depth: deep,
                timing: timings[1],
            },
        })
    }
}

impl Bench for Host {
    fn load(&mut self) -> f64 {
        load_averages().map_or(f64::INFINITY, |loads| loads[0])
    }

    fn measure(&mut self, row: &Row) -> Result<Observation, String> {
        match row.unit {
            Unit::Milliseconds => self.measure_command(row),
            Unit::Bytes => self.measure_size(row),
            Unit::NanosecondsPerOperation => self.measure_operations(row),
            Unit::Times if row.sizes.is_empty() => self.measure_growth(row),
            Unit::Times => self.measure_scaling(row),
        }
    }

    fn pause(&mut self) {
        thread::sleep(Duration::from_secs(PAUSE_SECONDS));
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.work);
    }
}

fn started_now() -> Stopwatch {
    let started = Instant::now();
    Box::new(move || started.elapsed())
}

fn new_run_folder(scratch: &Path) -> Result<PathBuf, String> {
    for number in 0.. {
        let folder = scratch.join(format!("pappaya-bench-{}-{number}", std::process::id()));
        match fs::create_dir(&folder) {
            Ok(()) => {
                fs::File::create_new(folder.join(RUN_MARKER))
                    .map_err(|e| format!("cannot mark {}: {e}", folder.display()))?;
                return Ok(folder);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("cannot make {}: {e}", folder.display())),
        }
    }
    Err(format!("no free folder name in {}", scratch.display()))
}

fn collapsed(path: &Path) -> PathBuf {
    let mut kept = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                kept.pop();
            }
            other => kept.push(other),
        }
    }
    kept
}

fn resolved(path: &Path) -> Option<PathBuf> {
    let collapsed = collapsed(path);
    let existing = collapsed
        .ancestors()
        .find(|folder| fs::symlink_metadata(folder).is_ok())?;
    let rest = collapsed.strip_prefix(existing).ok()?;
    Some(existing.canonicalize().ok()?.join(rest))
}

fn inside_a_run(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let resolved = resolved(path)?;
    resolved
        .ancestors()
        .skip(1)
        .any(|folder| folder.join(RUN_MARKER).is_file())
        .then_some(resolved)
}

pub fn empty_folder(path: &Path) -> Result<(), String> {
    let Some(folder) = inside_a_run(path) else {
        return Err(format!(
            "{} is not inside a folder this tool made for a run, so it is left alone",
            path.display()
        ));
    };
    if fs::symlink_metadata(&folder).is_ok() {
        fs::remove_dir_all(&folder)
            .map_err(|e| format!("cannot empty {}: {e}", folder.display()))?;
    }
    fs::create_dir_all(&folder).map_err(|e| format!("cannot make {}: {e}", folder.display()))
}

fn remove_stale(report: &Path) -> Result<(), String> {
    match fs::remove_file(report) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("cannot remove {}: {e}", report.display())),
    }
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn run(command: &mut Command, folder: &Path) -> Result<Output, String> {
    command
        .current_dir(folder)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot start {:?}: {e}", command.get_program()))
}

fn run_with_input(command: &mut Command, folder: &Path, input: &Path) -> Result<Output, String> {
    let file =
        fs::File::open(input).map_err(|e| format!("cannot read {}: {e}", input.display()))?;
    command
        .current_dir(folder)
        .stdin(file)
        .output()
        .map_err(|e| format!("cannot start {:?}: {e}", command.get_program()))
}

fn tail(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(5)..].join(" / ")
}

pub fn command_line(words: &[String]) -> String {
    words
        .iter()
        .map(|word| quoted(word))
        .collect::<Vec<_>>()
        .join(" ")
}

fn quoted(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-=,:+".contains(c));
    if plain {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

pub fn times_from_json(json: &str, status: i32) -> Result<Vec<f64>, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("hyperfine wrote bad JSON: {e}"))?;
    let result = &value["results"][0];
    let (times, codes): (Vec<Option<f64>>, Vec<Option<i64>>) =
        match result["measurements"].as_array() {
            Some(measurements) => (
                measurements
                    .iter()
                    .map(|measurement| measurement["time_wall_clock"]["value"].as_f64())
                    .collect(),
                measurements
                    .iter()
                    .map(|measurement| measurement["exit_code"].as_i64())
                    .collect(),
            ),
            None => (
                listed(&result["times"], serde_json::Value::as_f64),
                listed(&result["exit_codes"], serde_json::Value::as_i64),
            ),
        };
    let runs = codes.len();
    check_exit_codes(codes, status)?;
    if times.len() != runs {
        return Err(format!(
            "hyperfine's JSON gives {} times for {runs} timed runs",
            times.len()
        ));
    }
    times
        .into_iter()
        .map(|time| {
            time.ok_or_else(|| {
                "hyperfine's JSON gives no wall-clock time for a timed run".to_string()
            })
        })
        .collect()
}

fn listed<T>(
    array: &serde_json::Value,
    read: fn(&serde_json::Value) -> Option<T>,
) -> Vec<Option<T>> {
    array
        .as_array()
        .map(|items| items.iter().map(read).collect())
        .unwrap_or_default()
}

fn check_exit_codes(codes: Vec<Option<i64>>, status: i32) -> Result<(), String> {
    if codes.is_empty() {
        return Err("hyperfine's JSON gives no exit status for its timed runs".to_string());
    }
    match codes
        .into_iter()
        .find(|code| *code != Some(i64::from(status)))
    {
        None => Ok(()),
        Some(Some(code)) => Err(format!("a timed run exited with {code}, not {status}")),
        Some(None) => Err(format!(
            "a timed run ended without an exit status, not {status}"
        )),
    }
}

fn first_line(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
}

fn empty_if_cold(row: &Row, cache: &Path) -> Result<(), String> {
    if row.cache == Cache::Cold {
        empty_folder(cache)?;
    }
    Ok(())
}

pub fn load_averages() -> Option<[f64; 3]> {
    let text = first_line("sysctl", &["-n", "vm.loadavg"])
        .or_else(|| fs::read_to_string("/proc/loadavg").ok())?;
    let numbers: Vec<f64> = text
        .split_whitespace()
        .filter_map(|word| word.parse().ok())
        .take(3)
        .collect();
    numbers.try_into().ok()
}

pub fn commit(repo: &Path) -> String {
    let in_repo = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .current_dir(repo)
            .stdin(Stdio::null())
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
    };
    let Some(head) = in_repo(&["rev-parse", "HEAD"]) else {
        return UNKNOWN.to_string();
    };
    match in_repo(&["status", "--porcelain"]) {
        Some(status) if status.is_empty() => format!("{head} (clean tree)"),
        Some(_) => format!("{head} (with uncommitted changes)"),
        None => head,
    }
}

pub fn short_commit(repo: &Path) -> String {
    commit(repo).chars().take(7).collect()
}

pub fn machine() -> String {
    let cores = thread::available_parallelism().map_or(0, |n| n.get());
    let chip = first_line("sysctl", &["-n", "machdep.cpu.brand_string"])
        .unwrap_or_else(|| std::env::consts::ARCH.to_string());
    match first_line("sysctl", &["-n", "hw.model"]) {
        Some(model) => format!("{chip} ({model}), {cores} cores"),
        None => format!("{chip}, {cores} cores"),
    }
}

pub fn system() -> String {
    match (
        first_line("sw_vers", &["-productVersion"]),
        first_line("sw_vers", &["-buildVersion"]),
    ) {
        (Some(version), Some(build)) => format!("macOS {version} ({build})"),
        _ => first_line("uname", &["-sr"]).unwrap_or_else(|| UNKNOWN.to_string()),
    }
}

pub fn rustc_host() -> String {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    Command::new(rustc)
        .arg("-vV")
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .find_map(|line| line.strip_prefix("host: "))
                .map(|host| host.trim().to_string())
        })
        .filter(|host| !host.is_empty())
        .unwrap_or_else(|| UNKNOWN.to_string())
}

pub fn rustc_version() -> String {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    first_line(&rustc, &["--version"]).unwrap_or_else(|| UNKNOWN.to_string())
}

pub fn hyperfine_version(hyperfine: &Path) -> Option<String> {
    first_line(&hyperfine.to_string_lossy(), &["--version"])
}
