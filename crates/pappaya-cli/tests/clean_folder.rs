#![cfg(all(
    target_arch = "aarch64",
    any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))
))]

mod clean_runner;
mod command;
mod root;
mod runnable;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output, Stdio};

use clean_runner::{Clean, inside, outside, spellings};
use pappaya_cli::conformance::Workspace;
use pappaya_rust::build::CACHE_VARIABLE;
#[cfg(target_os = "macos")]
use pappaya_rust::build::{PINNED_RELEASE, Rustc, Toolchain, quiet_rustc};
use root::repo_root;

#[cfg(target_os = "macos")]
const TARGET: &str = "aarch64-apple-darwin";

#[cfg(target_os = "linux")]
const TARGET: &str = "aarch64-unknown-linux-gnu";

#[cfg(target_os = "macos")]
const LISTING_TOOL: [&str; 2] = ["/usr/bin/otool", "-L"];

#[cfg(target_os = "linux")]
const LISTING_TOOL: [&str; 1] = ["/usr/bin/ldd"];

#[cfg(target_os = "macos")]
const DEPLOYMENT_VARIABLE: &str = "MACOSX_DEPLOYMENT_TARGET";

#[cfg(target_os = "macos")]
const PLANTED_DEPLOYMENT_TARGET: &str = "15.0";

const CLEAN_PATH: &str = "/usr/bin:/bin";
const READ_KEYS: [&str; 11] = [
    "rule",
    "expect",
    "says",
    "unmapped",
    "strict",
    "strict-error",
    "output",
    "error",
    "status",
    "file",
    "written",
];

struct Pinned {
    status: i32,
    stdout: &'static str,
    stderr_opens: &'static str,
}

const SUM: Pinned = Pinned {
    status: 0,
    stdout: "55\n",
    stderr_opens: "",
};

const WORKED: Pinned = Pinned {
    status: 0,
    stdout: "Ann: merit\nDi: pass\nBo: fail\n",
    stderr_opens: "not a score: Cy x\n",
};

const ABORT: Pinned = Pinned {
    status: 2,
    stdout: "",
    stderr_opens: "R0002 (R15) at e7-position-out-of-range.pap, sentence 2 (e7-position-out-of-range.pap:2:1): Say the item at position 1 in the xs.\n",
};

struct Program {
    name: String,
    source: PathBuf,
    expectation: Vec<String>,
    pinned: Pinned,
}

impl Program {
    fn at(folder: &Path, name: &str, pinned: Pinned) -> Program {
        let expectation_file = folder.join(format!("{name}.expect"));
        let expectation: Vec<String> = fs::read_to_string(&expectation_file)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", expectation_file.display()))
            .lines()
            .map(String::from)
            .collect();
        for line in &expectation {
            let key = line.split_once(':').map(|(key, _)| key);
            assert!(
                key.is_some_and(|key| READ_KEYS.contains(&key)),
                "{name}: this test reads only the keys {READ_KEYS:?}, so it cannot honour {line:?}"
            );
        }
        let program = Program {
            name: name.to_string(),
            source: folder.join(format!("{name}.pap")),
            expectation,
            pinned,
        };
        assert_eq!(program.tagged("expect:"), ["accept"], "{name}");
        for (file, _) in program
            .files("file:")
            .iter()
            .chain(&program.files("written:"))
        {
            assert!(
                is_plain(file) && *file != program.file() && *file != program.name,
                "{name}: the file {file:?} is not a plain name apart from the program and its binary"
            );
        }
        program
    }

    fn file(&self) -> String {
        format!("{}.pap", self.name)
    }

    fn tagged(&self, tag: &str) -> Vec<&str> {
        self.expectation
            .iter()
            .filter_map(|line| line.strip_prefix(tag))
            .map(|rest| rest.strip_prefix(' ').unwrap_or(rest))
            .collect()
    }

    fn stream(&self, tag: &str) -> Vec<u8> {
        self.tagged(tag)
            .iter()
            .map(|line| format!("{line}\n"))
            .collect::<String>()
            .into_bytes()
    }

    fn files(&self, tag: &str) -> Vec<(String, String)> {
        self.tagged(tag)
            .iter()
            .map(|file| {
                let (name, text) = file.split_once(' ').unwrap_or((file, ""));
                (name.to_string(), text.replace("\\n", "\n"))
            })
            .collect()
    }

    fn placed_in(&self, folder: &Path) {
        fs::copy(&self.source, folder.join(self.file())).expect("the program is copied");
    }

    fn inputs_placed_in(&self, folder: &Path) {
        for (name, text) in self.files("file:") {
            let input = folder.join(&name);
            fs::create_dir_all(input.parent().expect("a folder")).expect("the input's folder");
            fs::write(input, text).expect("the input is written");
        }
    }

    fn expected(&self) -> Outcome {
        let mut entries = BTreeMap::new();
        for (name, text) in self
            .files("file:")
            .into_iter()
            .chain(self.files("written:"))
        {
            let name = PathBuf::from(name);
            for folder in name
                .ancestors()
                .skip(1)
                .filter(|folder| *folder != Path::new(""))
            {
                entries.insert(folder.to_path_buf(), Entry::Folder);
            }
            entries.insert(name, Entry::File(text.into_bytes()));
        }
        Outcome {
            stdout: self.stream("output:"),
            stderr: self.stream("error:"),
            status: Some(
                self.tagged("status:")
                    .first()
                    .map_or(0, |status| status.parse().expect("a status")),
            ),
            entries,
        }
    }

    fn pinned_problems(&self, outcome: &Outcome) -> Vec<String> {
        let pinned = &self.pinned;
        let mut problems = Vec::new();
        if outcome.status != Some(pinned.status) {
            problems.push(format!(
                "status {:?}, want {}",
                outcome.status, pinned.status
            ));
        }
        if text(&outcome.stdout) != pinned.stdout {
            problems.push(format!("standard output is not {:?}", pinned.stdout));
        }
        if !text(&outcome.stderr).starts_with(pinned.stderr_opens) {
            problems.push(format!(
                "standard error does not open with {:?}",
                pinned.stderr_opens
            ));
        }
        problems
            .into_iter()
            .map(|problem| format!("{}: {problem}", self.name))
            .collect()
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn is_plain(name: &str) -> bool {
    !name.is_empty()
        && Path::new(name)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn programs() -> [Program; 3] {
    let chapter_one = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/chapter-one");
    let english_cases = repo_root().join("spec/english-conformance");
    [
        Program::at(&chapter_one, "sum", SUM),
        Program::at(&english_cases, "e16-worked-program", WORKED),
        Program::at(&english_cases, "e7-position-out-of-range", ABORT),
    ]
}

#[derive(PartialEq, Debug)]
enum Entry {
    File(Vec<u8>),
    Folder,
    Link(PathBuf),
}

#[derive(PartialEq)]
struct Outcome {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    status: Option<i32>,
    entries: BTreeMap<PathBuf, Entry>,
}

impl Outcome {
    fn of(output: Output, folder: &Path, leaving_out: &str) -> Outcome {
        Outcome {
            stdout: output.stdout,
            stderr: output.stderr,
            status: output.status.code(),
            entries: entries_in(folder, leaving_out),
        }
    }

    fn shown(&self) -> String {
        let entries: BTreeMap<&PathBuf, String> = self
            .entries
            .iter()
            .map(|(name, entry)| {
                let shown = match entry {
                    Entry::File(bytes) => format!("file {:?}", text(bytes)),
                    other => format!("{other:?}"),
                };
                (name, shown)
            })
            .collect();
        format!(
            "status {:?}\n  stdout {:?}\n  stderr {:?}\n  entries {entries:?}",
            self.status,
            text(&self.stdout),
            text(&self.stderr)
        )
    }
}

fn entries_in(folder: &Path, leaving_out: &str) -> BTreeMap<PathBuf, Entry> {
    let mut found = BTreeMap::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in fs::read_dir(&current).expect("a folder the program used") {
            let entry = entry.expect("an entry");
            let entry_path = entry.path();
            let name = entry_path
                .strip_prefix(folder)
                .expect("inside the folder")
                .to_path_buf();
            let kind = entry
                .file_type()
                .expect("the entry's type, its link not followed");
            let seen = if kind.is_symlink() {
                Entry::Link(fs::read_link(&entry_path).expect("the link's target"))
            } else if kind.is_dir() {
                pending.push(entry_path.clone());
                Entry::Folder
            } else if kind.is_file() {
                Entry::File(fs::read(&entry_path).expect("a file the run left"))
            } else {
                panic!(
                    "{} is neither a file, a folder nor a link",
                    entry_path.display()
                )
            };
            if name != Path::new(leaving_out) {
                found.insert(name, seen);
            }
        }
    }
    found
}

fn shared_cache() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache")
}

fn ran_by_pappaya_run(program: &Program, parent: &Path) -> Outcome {
    let folder = new_folder(parent);
    program.placed_in(folder.folder());
    program.inputs_placed_in(folder.folder());
    let ran = command::pappaya()
        .current_dir(folder.folder())
        .env(CACHE_VARIABLE, shared_cache())
        .arg("run")
        .arg(program.file())
        .stdin(Stdio::null())
        .output()
        .expect("pappaya run starts");
    Outcome::of(ran, folder.folder(), &program.file())
}

#[cfg(target_os = "macos")]
fn plant_a_deployment_target(build: &mut Command) {
    build.env(DEPLOYMENT_VARIABLE, PLANTED_DEPLOYMENT_TARGET);
}

#[cfg(target_os = "linux")]
fn plant_a_deployment_target(_: &mut Command) {}

fn built_into(program: &Program, parent: &Path, cache: &Path, clean: &Path) {
    let folder = new_folder(parent);
    program.placed_in(folder.folder());
    let mut build = command::pappaya();
    build
        .current_dir(folder.folder())
        .env(CACHE_VARIABLE, cache)
        .arg("build")
        .arg(program.file());
    plant_a_deployment_target(&mut build);
    let built = build.output().expect("pappaya build starts");
    assert_eq!(
        (
            built.status.code(),
            text(&built.stdout),
            text(&built.stderr)
        ),
        (Some(0), String::new(), String::new()),
        "{} did not build silently",
        program.name
    );
    runnable::copy(
        &folder.folder().join(&program.name),
        &clean.join(&program.name),
    )
    .expect("the binary is copied");
}

fn new_folder(parent: &Path) -> Workspace {
    Workspace::create_in(parent).expect("a new empty folder")
}

fn record(line: &str) {
    std::io::stderr()
        .write_all(format!("clean folder: {TARGET}: {line}\n").as_bytes())
        .expect("the record is written");
}

fn said_by(command: &mut Command) -> String {
    let said = command.output().expect("the tool starts");
    assert!(
        said.status.success(),
        "{command:?} failed with {}: {}",
        said.status,
        text(&said.stderr)
    );
    text(&said.stdout)
}

fn allowed_libraries() -> BTreeSet<String> {
    let list = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/system-libraries")
        .join(format!("{TARGET}.txt"));
    fs::read_to_string(&list)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", list.display()))
        .lines()
        .map(String::from)
        .collect()
}

#[cfg(target_os = "macos")]
fn listed(listing: &str, shown_name: &str) -> Vec<String> {
    let mut lines = listing.lines();
    assert_eq!(lines.next(), Some(format!("{shown_name}:").as_str()));
    lines
        .map(|line| {
            let line = line.trim();
            line.split_once(" (compatibility version")
                .map_or(line, |(library, _)| library)
                .to_string()
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn listed(listing: &str, _: &str) -> Vec<String> {
    listing
        .lines()
        .map(|line| {
            let line = line.trim();
            line.rsplit_once(" (0x")
                .map_or(line, |(library, _)| library)
                .to_string()
        })
        .collect()
}

fn library_path(library: &str) -> Option<&Path> {
    let named = library
        .rsplit_once(" => ")
        .map_or(library, |(_, path)| path);
    named.starts_with('/').then(|| Path::new(named))
}

fn library_problems(clean: &Clean, name: &str, kept_out: &[PathBuf]) -> Vec<String> {
    let tool = LISTING_TOOL.join(" ");
    let shown_name = format!("./{name}");
    let listing = said_by(
        clean
            .command(LISTING_TOOL[0])
            .args(&LISTING_TOOL[1..])
            .arg(&shown_name),
    );
    for line in listing.lines() {
        record(&format!("{tool} {name}: {line}"));
    }
    let libraries = listed(&listing, &shown_name);
    let allowed = allowed_libraries();
    let mut problems = Vec::new();
    if libraries.is_empty() {
        problems.push(format!("{tool} lists no library for {name}"));
    }
    for library in &libraries {
        if !allowed.contains(library) {
            problems.push(format!(
                "{name} lists {library:?}, which system-libraries/{TARGET}.txt does not"
            ));
        }
        let Some(path) = library_path(library) else {
            continue;
        };
        let resolved = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        for place in kept_out
            .iter()
            .filter(|place| path.starts_with(place) || resolved.starts_with(place))
        {
            problems.push(format!(
                "{name} lists {library:?}, which resolves to {} inside {}",
                resolved.display(),
                place.display()
            ));
        }
    }
    problems
}

#[cfg(target_os = "macos")]
fn rustc_deployment_target(program: &Path) -> String {
    let pinned = Toolchain::find(Rustc::Pinned, program).expect("the pinned rustc the build runs");
    let said = said_by(quiet_rustc(pinned.rustc_path().as_os_str()).args([
        "--print",
        "deployment-target",
        "--target",
        TARGET,
    ]));
    let minimum = said
        .trim()
        .strip_prefix(&format!("{DEPLOYMENT_VARIABLE}="))
        .unwrap_or_else(|| panic!("rustc printed {said:?} for the deployment target"))
        .to_string();
    assert_ne!(
        minimum, PLANTED_DEPLOYMENT_TARGET,
        "the planted {DEPLOYMENT_VARIABLE} must differ from rustc's own"
    );
    record(&format!(
        "rustc {PINNED_RELEASE} --print deployment-target --target {TARGET}: {DEPLOYMENT_VARIABLE}={minimum}"
    ));
    let readme = fs::read_to_string(repo_root().join("README.md")).expect("README.md");
    assert!(
        readme.contains(&format!("macOS {minimum} or later")),
        "README.md does not say a built program is marked for macOS {minimum} or later"
    );
    minimum
}

#[cfg(target_os = "macos")]
fn marked_problems(clean: &Clean, name: &str) -> Vec<String> {
    let binary = clean.folder.folder().join(name);
    let minimum = rustc_deployment_target(&binary);
    let commands = said_by(
        clean
            .command("/usr/bin/otool")
            .arg("-l")
            .arg(format!("./{name}")),
    );
    let mut marked = Vec::new();
    let mut in_build_version = false;
    for line in commands.lines().map(str::trim) {
        if line.starts_with("Load command") {
            in_build_version = false;
        }
        in_build_version |= line == "cmd LC_BUILD_VERSION";
        if let Some(version) = line.strip_prefix("minos ").filter(|_| in_build_version) {
            marked.push(version.to_string());
        }
    }
    record(&format!(
        "otool -l {name}: LC_BUILD_VERSION minos {}, built with {DEPLOYMENT_VARIABLE}={PLANTED_DEPLOYMENT_TARGET} set",
        marked.join(", ")
    ));
    if marked == [minimum.as_str()] {
        return Vec::new();
    }
    vec![format!(
        "{name} is marked {marked:?}, not exactly rustc's macOS {minimum}"
    )]
}

#[cfg(target_os = "linux")]
fn marked_problems(_: &Clean, _: &str) -> Vec<String> {
    Vec::new()
}

#[cfg(target_os = "macos")]
fn record_the_system() {
    for line in said_by(&mut Command::new("/usr/bin/sw_vers")).lines() {
        record(&format!("sw_vers: {line}"));
    }
}

#[cfg(target_os = "linux")]
fn record_the_system() {
    record(&format!(
        "uname -sm: {}",
        said_by(Command::new("/bin/uname").arg("-sm")).trim()
    ));
}

fn ran_from_a_clean_folder(program: &Program, parent: &Path) {
    let name = &program.name;
    let clean = Clean::new(parent, Some(CLEAN_PATH)).expect("new folders for the clean run");
    let cache = new_folder(parent);
    let checkout = spellings(&repo_root()).expect("the checkout");
    let mut kept_out = checkout.to_vec();
    kept_out.extend(spellings(cache.folder()).expect("the cache"));
    let problems = clean.problems(&kept_out);
    assert!(problems.is_empty(), "{name}: {}", problems.join("\n"));
    assert_eq!(inside(cache.folder(), &checkout), None, "{name}: the cache");
    built_into(program, parent, cache.folder(), clean.folder.folder());
    let cached = fs::read_dir(cache.folder())
        .expect("the cache folder")
        .count();
    assert!(
        cached > 0,
        "{name}: the build left nothing in its new cache, so it did not use it"
    );
    fs::remove_dir_all(cache.folder()).expect("the cache is deleted");
    assert!(!cache.folder().exists(), "{name}: the cache is still there");
    record(&format!(
        "{name}: built cold into a new cache of {cached} entries, deleted before the binary ran"
    ));
    let mut problems = library_problems(&clean, name, &kept_out);
    problems.extend(marked_problems(&clean, name));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let ran = ran_by_pappaya_run(program, parent);
    let expected = program.expected();
    assert!(
        ran == expected,
        "{name}: pappaya run gave\n  {}\nwant\n  {}",
        ran.shown(),
        expected.shown()
    );
    program.inputs_placed_in(clean.folder.folder());
    let native = clean
        .command(format!("./{name}"))
        .output()
        .expect("the binary starts under the stripped environment");
    let native = Outcome::of(native, clean.folder.folder(), name);
    assert!(
        native == ran,
        "{name}: the binary in a clean folder gave\n  {}\nbut pappaya run gave\n  {}",
        native.shown(),
        ran.shown()
    );
    let pinned = program.pinned_problems(&native);
    assert!(pinned.is_empty(), "{}", pinned.join("\n"));
    record(&format!(
        "{name}: ran from a clean folder with status {:?}, {} bytes of standard output and {} of standard error, as pappaya run did",
        native.status,
        native.stdout.len(),
        native.stderr.len()
    ));
}

#[test]
fn built_programs_run_alike_from_a_clean_folder_loading_only_allowed_system_libraries() {
    let checkout = repo_root().canonicalize().expect("the checkout");
    let parent = outside(&checkout).expect("a temporary folder outside the checkout");
    for program in programs() {
        ran_from_a_clean_folder(&program, &parent);
    }
    record_the_system();
}
