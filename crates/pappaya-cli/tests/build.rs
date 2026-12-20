#[cfg(unix)]
mod bounded;
mod command;
mod common;
#[cfg(unix)]
mod digest;
#[cfg(unix)]
mod executable;
#[cfg(unix)]
mod runnable;
mod runtime_cache;

#[cfg(unix)]
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{Scratch, text};
#[cfg(unix)]
use pappaya_cli::conformance::Workspace;
#[cfg(unix)]
use pappaya_cli::places::claim;
#[cfg(unix)]
use pappaya_rust::build::{Binary, LINT_CAP};
use pappaya_rust::build::{CACHE_VARIABLE, RUSTC_VARIABLE};
#[cfg(unix)]
use pappaya_rust::build::{RUNTIME_ENTRY, Rustc, Toolchain, linker_on_path};
#[cfg(unix)]
use pappaya_rust::inputs::{INPUTS_FILE, escaped, file_digest};
use pappaya_rust::map::SourceMap;
use pappaya_rust::{MAP_FILE, PROGRAM_CRATE, PROGRAM_FILE, SHIM_FILE};
#[cfg(unix)]
use runtime_cache::{
    RUN_THE_REAL_RUSTC, host, in_rustup_root, is_version_probe, open_gate_once_asked,
    pinned_release, pinned_toolchain, recording_rustc, recording_rustc_finishing,
    recording_rustup_root, runtime_compiles,
};
use runtime_cache::{cache_entries, one_runtime_and_its_lock, real_rustc};

const GREETING: &str = "\
function main(args: List[String], out: Stdout) {
    print(out, \"Hello, \" + join(args, \" and \") + \".\");
}
";

fn cache() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pappaya-runtime-cache")
}

fn pappaya(folder: &Path, args: &[&str]) -> Output {
    command::pappaya()
        .current_dir(folder)
        .env(CACHE_VARIABLE, cache())
        .args(args)
        .output()
        .expect("pappaya starts")
}

#[test]
fn build_names_the_binary_after_the_program_and_prints_nothing() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let built = pappaya(scratch.dir(), &["build", "greet.papx"]);
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    assert_eq!(text(&built.stdout), "");
    assert_eq!(text(&built.stderr), "");
    let binary = scratch
        .dir()
        .join("greet")
        .with_extension(std::env::consts::EXE_EXTENSION);
    let ran = Command::new(binary)
        .args(["Ada", "Grace"])
        .output()
        .expect("the binary starts");
    assert_eq!(ran.status.code(), Some(0));
    assert_eq!(text(&ran.stdout), "Hello, Ada and Grace.\n");
}

#[test]
fn build_writes_the_rust_and_its_source_map_on_request() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let built = pappaya(
        scratch.dir(),
        &["build", "greet.papx", "-o", "hello", "--emit-rust", "rust"],
    );
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    let rust = scratch.dir().join("rust");
    let program = fs::read_to_string(rust.join(PROGRAM_FILE)).expect("the program's Rust");
    assert!(program.contains("pub fn main("), "{program}");
    assert!(fs::read_to_string(rust.join(SHIM_FILE)).is_ok());
    let map = SourceMap::parse(&fs::read_to_string(rust.join(MAP_FILE)).expect("the source map"))
        .expect("a valid source map");
    assert_eq!(map.source, "greet.papx");
    assert!(scratch.dir().join("hello").exists() || scratch.dir().join("hello.exe").exists());
}

#[test]
fn build_refuses_a_program_that_fails_the_check_as_check_does() {
    let scratch = Scratch::new();
    scratch.file(
        "broken.papx",
        "function main(out: Stdout) {\n    let n = 1;\n    n = 2;\n}\n",
    );
    let checked = pappaya(scratch.dir(), &["check", "broken.papx"]);
    let built = pappaya(scratch.dir(), &["build", "broken.papx"]);
    assert_eq!(built.status.code(), Some(3));
    assert_eq!(text(&built.stderr), text(&checked.stderr));
    assert!(text(&built.stderr).contains("E0200"));
    assert!(!scratch.dir().join("broken").exists());
}

#[test]
fn build_without_rustc_says_what_it_needs() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let built = command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, cache())
        .env(RUSTC_VARIABLE, scratch.dir().join("no-such-rustc"))
        .args(["build", "greet.papx", "--allow-other-rustc"])
        .output()
        .expect("pappaya starts");
    assert_eq!(built.status.code(), Some(69));
    let stderr = text(&built.stderr);
    assert!(stderr.starts_with("pappaya: cannot run rustc"), "{stderr}");
    assert!(stderr.contains(RUSTC_VARIABLE), "{stderr}");
}

#[cfg(unix)]
#[test]
fn a_rustc_that_reports_no_version_is_status_69_with_its_reason() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    for (rustc, reason) in [
        (
            "/bin/echo",
            "`/bin/echo -vV` did not report a rustc version; it printed \"-vV\"",
        ),
        (
            "/usr/bin/false",
            "`/usr/bin/false -vV` failed with exit status: 1",
        ),
    ] {
        let built = command::pappaya()
            .current_dir(scratch.dir())
            .env(CACHE_VARIABLE, cache())
            .env(RUSTC_VARIABLE, rustc)
            .args(["build", "greet.papx", "--allow-other-rustc"])
            .output()
            .expect("pappaya starts");
        assert_eq!(built.status.code(), Some(69), "{rustc}");
        let stderr = text(&built.stderr);
        assert!(
            stderr.starts_with(&format!("pappaya: cannot run rustc ({reason});")),
            "{stderr}"
        );
        assert!(!scratch.dir().join("greet").exists());
    }
}

const HONOURED_BY_RUSTC: [&str; 16] = [
    "PATH",
    "HOME",
    "USERPROFILE",
    "RUSTUP_HOME",
    "CARGO_HOME",
    "RUSTUP_TOOLCHAIN",
    "TMPDIR",
    "TEMP",
    "TMP",
    "SYSTEMROOT",
    "DEVELOPER_DIR",
    "SDKROOT",
    "LD_LIBRARY_PATH",
    "DYLD_LIBRARY_PATH",
    "DYLD_FALLBACK_LIBRARY_PATH",
    "RUSTUP_AUTO_INSTALL",
];

const SET_BY_THE_SHELL: [&str; 4] = ["PWD", "OLDPWD", "SHLVL", "_"];

#[cfg(unix)]
#[test]
fn rustc_runs_with_only_the_honoured_variables_so_its_log_cannot_fail_a_build() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let seen = scratch.dir().join("seen");
    let rustc = real_rustc();
    let script = scratch.dir().join("listing-rustc");
    executable::write(
        &script,
        &format!(
            "#!/bin/sh\nenv >> '{}'\nDYLD_FALLBACK_LIBRARY_PATH='{}' exec '{}' \"$@\"\n",
            seen.display(),
            rustc
                .parent()
                .and_then(Path::parent)
                .expect("a sysroot")
                .join("lib")
                .display(),
            rustc.display()
        ),
    );
    let built = command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, cache())
        .env(RUSTC_VARIABLE, &script)
        .env("RUSTC_LOG", "info")
        .env("RUSTFLAGS", "-D warnings")
        .env("RUSTC_BOOTSTRAP", "1")
        .env("PAPPAYA_STRAY", "1")
        .args(["build", "greet.papx", "--allow-other-rustc"])
        .output()
        .expect("pappaya starts");
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    let listed = fs::read_to_string(&seen).expect("rustc's environment");
    let names: std::collections::BTreeSet<&str> = listed
        .lines()
        .filter_map(|line| line.split_once('=').map(|(name, _)| name))
        .collect();
    let strays: Vec<&&str> = names
        .iter()
        .filter(|name| !HONOURED_BY_RUSTC.contains(name) && !SET_BY_THE_SHELL.contains(name))
        .collect();
    assert!(strays.is_empty(), "{strays:?}");
    assert!(
        names.contains("RUSTUP_AUTO_INSTALL") && names.contains("PATH"),
        "{names:?}"
    );
    let ran = Command::new(scratch.dir().join("greet"))
        .arg("Ada")
        .output()
        .expect("the binary starts");
    assert_eq!(text(&ran.stdout), "Hello, Ada.\n");
}

#[test]
fn build_refuses_a_file_that_is_neither_papx_nor_pap_as_run_does() {
    let scratch = Scratch::new();
    scratch.file("greet.txt", GREETING);
    let built = pappaya(scratch.dir(), &["build", "greet.txt"]);
    let ran = pappaya(scratch.dir(), &["run", "greet.txt"]);
    assert_eq!(built.status.code(), ran.status.code());
    assert_eq!(text(&built.stderr), text(&ran.stderr));
}

const FOLDER_MAIN: &str = "Let the width be 60.\nIf the width is big, say \"big\".\n";
const FOLDER_HELPER: &str = "Each number is big when it is more than 50.\n";

fn folder_program(scratch: &Scratch) -> [PathBuf; 2] {
    [
        scratch.file("app/main.pap", FOLDER_MAIN),
        scratch.file("app/helper.pap", FOLDER_HELPER),
    ]
}

fn said_by(binary: &Path) -> Output {
    command::colourless(Command::new(binary))
        .output()
        .expect("the binary starts")
}

fn folder_binary() -> PathBuf {
    Path::new("app").join(format!("app{}", std::env::consts::EXE_SUFFIX))
}

#[test]
fn build_writes_a_folder_program_inside_the_folder_under_the_folder_s_own_name() {
    for (from, named) in [("", "app"), ("", "app/"), ("", "./app/."), ("app", ".")] {
        let scratch = Scratch::new();
        folder_program(&scratch);
        let built = pappaya(&scratch.dir().join(from), &["build", named]);
        assert_eq!(
            built.status.code(),
            Some(0),
            "{named}: {}",
            text(&built.stderr)
        );
        assert_eq!(text(&built.stdout), "", "{named}");
        assert_eq!(text(&built.stderr), "", "{named}");
        let ran = said_by(&scratch.dir().join(folder_binary()));
        assert_eq!(ran.status.code(), Some(0), "{named}");
        assert_eq!(text(&ran.stdout), "big\n", "{named}");
        let left: Vec<PathBuf> = tree(scratch.dir())
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        let mut want = vec![
            PathBuf::from("app"),
            PathBuf::from("app/helper.pap"),
            PathBuf::from("app/main.pap"),
            folder_binary(),
        ];
        want.sort();
        assert_eq!(left, want, "{named}");
    }
}

#[test]
fn a_folder_with_no_name_of_its_own_is_refused_and_asked_for_an_output() {
    let root = Path::new("/");
    let listed = |folder: &Path| -> Vec<PathBuf> {
        let mut names: Vec<PathBuf> = fs::read_dir(folder)
            .expect("the root folder is listed")
            .map(|entry| entry.expect("an entry").path())
            .collect();
        names.sort();
        names
    };
    let before = listed(root);
    let scratch = Scratch::new();
    for (from, named) in [(root, "."), (scratch.dir(), "/"), (scratch.dir(), "/..")] {
        let built = pappaya(from, &["build", named]);
        assert_eq!(
            built.status.code(),
            Some(64),
            "{named}: {}",
            text(&built.stderr)
        );
        assert_eq!(text(&built.stdout), "", "{named}");
        assert_eq!(
            text(&built.stderr),
            format!(
                "pappaya: {named}: a folder program is built under the folder's own name, and this folder has none; name the program with -o; there is no sentence to point at\n"
            ),
            "{named}"
        );
    }
    assert_eq!(listed(root), before);
    assert!(tree(scratch.dir()).is_empty());
}

#[test]
fn a_folder_named_like_a_pappaya_file_builds_only_to_an_output_named_with_o() {
    let scratch = Scratch::new();
    let inputs = [
        scratch.file("app.pap/main.pap", FOLDER_MAIN),
        scratch.file("app.pap/helper.pap", FOLDER_HELPER),
    ];
    let fingerprinted = fingerprints(&inputs);
    let before = tree(scratch.dir());
    for (args, said) in [
        (
            &["build", "app.pap"][..],
            "pappaya: app.pap: a folder program is built under the folder's own name, and app.pap/app.pap would be a Pappaya file; name the program with -o; there is no sentence to point at\n",
        ),
        (
            &["build", "app.pap", "-o", "app.pap/app.pap"][..],
            "pappaya build: the output app.pap/app.pap would be a Pappaya file; name another output with -o; there is no sentence to point at\n",
        ),
    ] {
        let built = pappaya(scratch.dir(), args);
        assert_eq!(built.status.code(), Some(64), "{args:?}");
        assert_eq!(text(&built.stderr), said, "{args:?}");
        assert_eq!(fingerprints(&inputs), fingerprinted, "{args:?}");
        assert_eq!(tree(scratch.dir()), before, "{args:?}");
    }
    let built = pappaya(scratch.dir(), &["build", "app.pap", "-o", "app.pap/app"]);
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    assert_eq!(
        text(&said_by(&scratch.dir().join("app.pap/app")).stdout),
        "big\n"
    );
    assert_eq!(fingerprints(&inputs), fingerprinted);
}

#[test]
fn a_folder_program_s_abort_built_is_its_abort_run_byte_for_byte() {
    let scratch = Scratch::new();
    scratch.file(
        "app/main.pap",
        "Say \"before\".\nLet the xs be a list of 4.\nIf 60 is big, say the item at position 1 in the xs.\n",
    );
    scratch.file("app/helper.pap", FOLDER_HELPER);
    let ran = pappaya(scratch.dir(), &["run", "app"]);
    let built = pappaya(scratch.dir(), &["build", "app"]);
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    let native = said_by(&scratch.dir().join(folder_binary()));
    assert_eq!(ran.status.code(), Some(2), "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "before\n");
    assert_eq!(
        text(&ran.stderr).lines().next(),
        Some(
            "R0002 (R15) at main.pap, sentence 3 (main.pap:3:1): If 60 is big, say the item at position 1 in the xs."
        ),
        "{}",
        text(&ran.stderr)
    );
    assert_eq!(native.status.code(), ran.status.code());
    assert_eq!(native.stdout, ran.stdout);
    assert_eq!(native.stderr, ran.stderr);
}

#[cfg(target_os = "macos")]
const NO_NETWORK_PROFILE: &str = "(version 1)(allow default)(deny network*)";

#[cfg(any(target_os = "macos", target_os = "linux"))]
const NETWORK_VARIABLE: &str = "PAPPAYA_NETWORK";

#[cfg(any(target_os = "macos", target_os = "linux"))]
const PROBE_MARKER: &str = "the probe runs inside the wrapper";

#[cfg(any(target_os = "macos", target_os = "linux"))]
const TCP_PROBE: &str = "printf '%s\\n' \"$0\"; : <> /dev/tcp/1.1.1.1/443";

#[cfg(any(target_os = "macos", target_os = "linux"))]
struct NoNetwork {
    place: &'static str,
    refusal: &'static str,
    wrapper: Vec<&'static str>,
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
impl NoNetwork {
    fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = match self.wrapper.split_first() {
            Some((wrapper, arguments)) => {
                let mut command = Command::new(wrapper);
                command.args(arguments).arg(program);
                command
            }
            None => Command::new(program),
        };
        command.stdin(std::process::Stdio::null());
        command::colourless(command)
    }
}

#[cfg(target_os = "macos")]
fn no_network() -> Option<NoNetwork> {
    Some(NoNetwork {
        place: "macOS, under sandbox-exec with (deny network*)",
        refusal: "Operation not permitted",
        wrapper: vec!["/usr/bin/sandbox-exec", "-p", NO_NETWORK_PROFILE],
    })
}

#[cfg(target_os = "linux")]
fn no_network() -> Option<NoNetwork> {
    (std::env::var(NETWORK_VARIABLE).as_deref() == Ok("none")).then_some(NoNetwork {
        place: "Linux, in the gate's container started with --network none",
        refusal: "Network is unreachable",
        wrapper: Vec::new(),
    })
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn record(line: &str) {
    use std::io::Write;
    std::io::stderr()
        .write_all(format!("offline: {line}\n").as_bytes())
        .expect("the record is written");
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn said_in(expectation: &Path) -> String {
    fs::read_to_string(expectation)
        .expect("an expectation")
        .lines()
        .filter_map(|line| line.strip_prefix("output: "))
        .map(|line| format!("{line}\n"))
        .collect()
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn denied_connection(sandbox: &NoNetwork) -> Result<String, String> {
    let probe = sandbox
        .command("/bin/bash")
        .args(["-c", TCP_PROBE, PROBE_MARKER])
        .output()
        .map_err(|error| format!("{}: the wrapper did not start: {error}", sandbox.place))?;
    let said = text(&probe.stderr);
    let shown = format!(
        "{}: {} with standard output {:?} and standard error {said:?}",
        sandbox.place,
        probe.status,
        text(&probe.stdout)
    );
    if text(&probe.stdout) != format!("{PROBE_MARKER}\n") {
        return Err(format!("the probe never ran inside the wrapper: {shown}"));
    }
    if probe.status.code() != Some(1) || !said.contains(&format!("connect: {}", sandbox.refusal)) {
        return Err(format!(
            "the probe ran, but its connection was not refused with {:?}: {shown}",
            sandbox.refusal
        ));
    }
    Ok(format!(
        "{}: control: the probe ran inside the wrapper and its TCP connection to 1.1.1.1:443 was refused ({}): {}",
        sandbox.place,
        probe.status,
        said.lines().next().unwrap_or_default()
    ))
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn a_wrapper_that_fails_to_start_or_lets_the_probe_connect_is_not_taken_for_no_network() {
    for (stands_for, script) in [
        (
            "a sandbox that cannot apply its profile",
            "printf 'sandbox-exec: sandbox_apply: Operation not permitted\\n' >&2; exit 71",
        ),
        (
            "a wrapper that fails with the words of a refused connection",
            "printf '/bin/bash: connect: Operation not permitted\\n' >&2; exit 1",
        ),
        (
            "a probe whose connection was made",
            "printf '%s\\n' \"$4\"; exit 0",
        ),
        (
            "a probe whose connection failed for another reason",
            "printf '%s\\n' \"$4\"; printf '/bin/bash: connect: Connection refused\\n' >&2; exit 1",
        ),
    ] {
        let wrapper = NoNetwork {
            place: stands_for,
            refusal: "Operation not permitted",
            wrapper: vec!["/bin/sh", "-c", script, "wrapper"],
        };
        let taken = denied_connection(&wrapper);
        assert!(
            taken.is_err(),
            "{stands_for} was taken for no network: {taken:?}"
        );
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn sum_and_a_folder_program_build_cold_then_warm_with_no_network() {
    let Some(sandbox) = no_network() else {
        record(&format!(
            "Linux: not run, since only the gate's container, which sets {NETWORK_VARIABLE}=none, is known to have no network"
        ));
        return;
    };
    record(&denied_connection(&sandbox).unwrap_or_else(|why| panic!("{why}")));
    let chapter_one = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/chapter-one");
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/english-conformance");
    let scratch = Scratch::new();
    let copy = |from: PathBuf, to: &str| {
        scratch.file(to, &fs::read_to_string(from).expect("a program file"));
    };
    copy(chapter_one.join("sum.pap"), "sum.pap");
    for name in ["main.pap", "glossary.pap"] {
        copy(
            suite.join("e1-glossary-file").join(name),
            &format!("e1-glossary-file/{name}"),
        );
    }
    let programs = [
        ("sum.pap", "sum", chapter_one.join("sum.expect")),
        (
            "e1-glossary-file",
            "e1-glossary-file/e1-glossary-file",
            suite.join("e1-glossary-file.expect"),
        ),
    ];
    for (program, binary, expectation) in programs {
        let binary = scratch.dir().join(binary);
        let cache = Scratch::new();
        assert_eq!(cache_entries(cache.dir()), Vec::<String>::new());
        let mut cold = None;
        for (warmth, runtime_kept) in [
            (
                "cold, with a new empty cache",
                "its runtime compiled into the cache",
            ),
            ("warm, with the same cache", "the same runtime used again"),
        ] {
            let shown = format!("{}: {program}, {warmth}", sandbox.place);
            assert!(
                fs::symlink_metadata(&binary).is_err(),
                "{shown}: the output is there before the build"
            );
            let built = sandbox
                .command(env!("CARGO_BIN_EXE_pappaya"))
                .current_dir(scratch.dir())
                .env(CACHE_VARIABLE, cache.dir())
                .args(["build", program])
                .output()
                .expect("pappaya starts");
            assert_eq!(
                built.status.code(),
                Some(0),
                "{shown}: {}",
                text(&built.stderr)
            );
            assert_eq!(text(&built.stdout), "", "{shown}");
            assert_eq!(text(&built.stderr), "", "{shown}");
            let made = fs::metadata(one_runtime_and_its_lock(cache.dir()))
                .and_then(|metadata| metadata.modified())
                .expect("the runtime's modification time");
            let entries = cache_entries(cache.dir());
            let (cold_entries, cold_made) = cold.get_or_insert((entries.clone(), made));
            assert_eq!(
                *cold_entries, entries,
                "{shown}: the cache's entries changed"
            );
            assert_eq!(*cold_made, made, "{shown}: the runtime was compiled again");
            let ran = sandbox
                .command(&binary)
                .output()
                .expect("the program starts");
            assert_eq!(ran.status.code(), Some(0), "{shown}: {}", text(&ran.stderr));
            assert_eq!(text(&ran.stdout), said_in(&expectation), "{shown}");
            fs::remove_file(&binary).expect("the program is let go before the next build");
            record(&format!(
                "{shown}: built ({}), its own executable written, {runtime_kept}; the program says {:?}",
                built.status,
                text(&ran.stdout)
            ));
        }
    }
}

#[test]
fn the_default_output_drops_only_the_last_extension() {
    let scratch = Scratch::new();
    scratch.file("report.papx.v2.papx", GREETING);
    let other = scratch.file("report.papx", "another program");
    let built = pappaya(scratch.dir(), &["build", "report.papx.v2.papx"]);
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    let binary = format!("report.papx.v2{}", std::env::consts::EXE_SUFFIX);
    assert!(scratch.dir().join(binary).is_file());
    assert_eq!(
        fs::read_to_string(other).expect("untouched"),
        "another program"
    );
}

const SAYS_HI: &str = "Say \"hi\".\n";

#[cfg(unix)]
fn fingerprints(inputs: &[PathBuf]) -> Vec<(String, std::time::SystemTime)> {
    inputs
        .iter()
        .map(|input| {
            let modified = fs::metadata(input)
                .and_then(|metadata| metadata.modified())
                .expect("a modification time");
            (digest::sha256(input), modified)
        })
        .collect()
}

#[cfg(unix)]
#[test]
fn build_refuses_to_write_over_its_own_program_naming_it_and_builds_a_fresh_output() {
    let scratch = Scratch::new();
    let strict = scratch.file("greet.papx", GREETING);
    let english = scratch.file("x.pap", SAYS_HI);
    let inputs = [strict, english];
    let cache = scratch.dir().join("cache");
    let fingerprinted = fingerprints(&inputs);
    let before = tree(scratch.dir());
    for (program, output) in [("greet.papx", "./greet.papx"), ("x.pap", "x.pap")] {
        let built = build_cached(scratch.dir(), &cache, &["build", program, "-o", output]);
        let said = text(&built.stderr);
        assert_eq!(built.status.code(), Some(64), "{program}: {said}");
        assert!(
            said.contains(&format!("{output} is the program file {program}")),
            "{program}: {said}"
        );
        assert_eq!(fingerprints(&inputs), fingerprinted, "{program}");
        assert_eq!(tree(scratch.dir()), before, "{program}");
    }
    let built = build_cached(scratch.dir(), &cache, &["build", "x.pap", "-o", "out"]);
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    assert_eq!(greeting_of(&scratch.dir().join("out")), "hi\n");
    assert_eq!(fingerprints(&inputs), fingerprinted);
}

fn build_cached(folder: &Path, cache: &Path, args: &[&str]) -> Output {
    command::pappaya()
        .current_dir(folder)
        .env(CACHE_VARIABLE, cache)
        .args(args)
        .output()
        .expect("pappaya starts")
}

#[cfg(unix)]
fn assert_refused_naming(built: &Output, named: &str) {
    let said = text(&built.stderr);
    assert_eq!(built.status.code(), Some(64), "{said}");
    assert!(
        said.contains(&format!("the program file {named}")),
        "{said}"
    );
}

#[cfg(unix)]
#[test]
fn claim_names_an_input_through_its_named_folder_and_before_any_clash_between_outputs() {
    let scratch = Scratch::new();
    let real = scratch.file("elsewhere/real.pap", SAYS_HI);
    let app = scratch.dir().join("app");
    fs::create_dir(&app).expect("the program's folder");
    let linked = app.join("main.pap");
    std::os::unix::fs::symlink(&real, &linked).expect("an input that is a link");
    let here = scratch.dir().join("here");
    let plain = scratch.file("here/x.pap", SAYS_HI);
    let linked_inputs = [linked.clone()];
    let plain_inputs = [plain.clone()];
    let emitted = here.join(PROGRAM_FILE);
    let beside = app.join("out");
    let cases: [(&[PathBuf], &Path, Option<&Path>, &Path); 3] = [
        (&linked_inputs, &app, None, &linked),
        (&linked_inputs, &beside, Some(&app), &linked),
        (&plain_inputs, &emitted, Some(&here), &plain),
    ];
    let watched = [real, plain.clone()];
    let fingerprinted = fingerprints(&watched);
    let before = tree(scratch.dir());
    for (inputs, output, folder, named) in cases {
        let shown = format!("-o {} --emit-rust {folder:?}", output.display());
        let Some(refused) = claim(inputs, Binary::Named(output), folder, None).err() else {
            panic!("{shown} is claimed");
        };
        assert_eq!(refused.exit_status(), 64, "{shown}: {refused}");
        assert!(
            refused
                .to_string()
                .contains(&format!("the program file {}", named.display())),
            "{shown}: {refused}"
        );
        assert_eq!(fingerprints(&watched), fingerprinted, "{shown}");
        assert_eq!(tree(scratch.dir()), before, "{shown}");
    }
}

#[cfg(unix)]
#[test]
fn an_input_that_is_the_runtime_lock_is_refused_before_the_build_writes() {
    let scratch = Scratch::new();
    let program = scratch.file("x.pap", SAYS_HI);
    let cache = scratch.dir().join("cache");
    let warmed = build_cached(scratch.dir(), &cache, &["build", "x.pap", "-o", "warm"]);
    assert_eq!(warmed.status.code(), Some(0), "{}", text(&warmed.stderr));
    let entry = cache_entries(&cache)
        .into_iter()
        .find(|name| !name.ends_with(".lock"))
        .expect("the runtime entry");
    let lock = cache.join(format!("{entry}.lock"));
    fs::remove_file(&lock).expect("the lock is let go");
    fs::hard_link(&program, &lock).expect("the lock is the program's file");
    let inputs = [program];
    let fingerprinted = fingerprints(&inputs);
    let before = tree(scratch.dir());
    let built = build_cached(scratch.dir(), &cache, &["build", "x.pap", "-o", "out"]);
    assert_refused_naming(&built, "x.pap");
    assert!(text(&built.stderr).contains(&format!("{entry}.lock")));
    assert_eq!(fingerprints(&inputs), fingerprinted);
    assert_eq!(tree(scratch.dir()), before);
}

#[cfg(unix)]
fn rustc_that_first_runs(folder: &Path, step: &str) -> PathBuf {
    let rustc = folder.join("tools/rustc");
    executable::write(
        &rustc,
        &format!(
            "#!/bin/sh\ncase \" $* \" in\n*\" --crate-name {PROGRAM_CRATE} \"*) {step} ;;\nesac\nexec '{}' \"$@\"\n",
            real_rustc().display()
        ),
    );
    rustc
}

#[cfg(unix)]
#[test]
fn implicit_output_preserves_existing_files_and_points_to_a_named_rebuild() {
    use std::os::unix::fs::MetadataExt;
    for (source, output) in [
        ("sales.csv.pap", "sales.csv"),
        ("src/report.papx", "report"),
        ("app", "app/app"),
    ] {
        let scratch = Scratch::new();
        match source {
            "app" => {
                folder_program(&scratch);
            }
            "src/report.papx" => {
                scratch.file(source, GREETING);
            }
            _ => {
                scratch.file(source, SAYS_HI);
            }
        }
        let file = scratch.file(output, "item,total\npaper,42\n");
        let metadata = || {
            let m = fs::metadata(&file).expect("the original file");
            (m.dev(), m.ino(), m.mode(), m.mtime(), m.mtime_nsec())
        };
        let before = (tree(scratch.dir()), metadata());
        let built = pappaya(scratch.dir(), &["build", source]);
        let said = text(&built.stderr);
        assert_eq!(built.status.code(), Some(64), "{source}: {said}");
        assert!(
            said.contains(output) && said.contains("already exists") && said.contains("-o"),
            "{said}"
        );
        assert_eq!((tree(scratch.dir()), metadata()), before);
    }
}

#[cfg(unix)]
#[test]
fn implicit_output_keeps_a_dangling_link() {
    let scratch = Scratch::new();
    scratch.file("x.pap", SAYS_HI);
    let output = scratch.dir().join("x");
    std::os::unix::fs::symlink("missing", &output).expect("a dangling link");
    let built = pappaya(scratch.dir(), &["build", "x.pap"]);
    assert_eq!(built.status.code(), Some(64), "{}", text(&built.stderr));
    assert_eq!(
        fs::read_link(output).expect("the link"),
        Path::new("missing")
    );
    assert!(!scratch.dir().join("missing").exists());
}

#[cfg(unix)]
#[test]
fn implicit_output_keeps_a_file_that_appears_during_compilation() {
    let scratch = Scratch::new();
    scratch.file("app/x.pap", SAYS_HI);
    let output = scratch.dir().join("x");
    let rustc = rustc_that_first_runs(
        scratch.dir(),
        &format!(
            "printf late > '{0}.tmp' && /bin/mv '{0}.tmp' '{0}' || exit 1",
            output.display()
        ),
    );
    let built = command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, cache())
        .env(RUSTC_VARIABLE, rustc)
        .args(["build", "app/x.pap", "--allow-other-rustc"])
        .output()
        .expect("pappaya starts");
    let said = text(&built.stderr);
    assert_eq!(built.status.code(), Some(64), "{said}");
    assert!(
        said.contains("x already exists") && said.contains("-o"),
        "{said}"
    );
    assert_eq!(fs::read(output).expect("the new file"), b"late");
}

#[cfg(unix)]
#[test]
fn implicit_rustc_log_does_not_replace_a_user_file_on_failure() {
    let scratch = Scratch::new();
    scratch.file("x.pap", SAYS_HI);
    let log = scratch.file("rust/rustc-stderr.txt", "saved report");
    let rustc = rustc_that_first_runs(scratch.dir(), "exit 1");
    let built = command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, cache())
        .env(RUSTC_VARIABLE, rustc)
        .args([
            "build",
            "x.pap",
            "--allow-other-rustc",
            "--emit-rust",
            "rust",
        ])
        .output()
        .expect("pappaya starts");
    assert_eq!(built.status.code(), Some(70), "{}", text(&built.stderr));
    assert_eq!(fs::read(log).expect("the old report"), b"saved report");
    assert!(!scratch.dir().join("x").exists());
}

#[cfg(unix)]
#[test]
fn implicit_output_can_be_avoided_and_a_named_rebuild_survives_a_failed_link() {
    let scratch = Scratch::new();
    let data = scratch.file("sales.csv", "untouched");
    let args = ["build", "sales.csv.pap", "-o", "bin/app"];
    let output = scratch.dir().join("bin/app");
    fs::create_dir(scratch.dir().join("bin")).expect("a separate folder");
    for word in ["first", "second"] {
        scratch.file("sales.csv.pap", &format!("Say \"{word}\".\n"));
        let built = pappaya(scratch.dir(), &args);
        assert!(built.status.success(), "{}", text(&built.stderr));
        assert_eq!(text(&said_by(&output).stdout), format!("{word}\n"));
    }
    let tools = Scratch::new();
    let recording = recording_rustc_finishing(
        tools.dir(),
        &format!(
            "case \"$*\" in *'--crate-type bin'*) echo 'failed link' >&2; exit 1 ;; esac\n{RUN_THE_REAL_RUSTC}"
        ),
    );
    fs::write(&recording.gate, "").expect("the gate opens");
    let before = tree(scratch.dir());
    let built = command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, cache())
        .env(RUSTC_VARIABLE, recording.rustc)
        .args(args)
        .arg("--allow-other-rustc")
        .output()
        .expect("pappaya starts");
    assert_eq!(built.status.code(), Some(70), "{}", text(&built.stderr));
    assert!(text(&built.stderr).contains("failed link"));
    assert!(tree(scratch.dir()) == before);
    assert_eq!(fs::read(data).expect("the data"), b"untouched");
}

#[cfg(unix)]
fn build_through(scratch: &Scratch, rustc: &Path, output: &str) -> Output {
    command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, scratch.dir().join("cache"))
        .env(RUSTC_VARIABLE, rustc)
        .args(["build", "app/x.pap", "-o", output, "--allow-other-rustc"])
        .output()
        .expect("pappaya starts")
}

#[cfg(unix)]
#[test]
fn a_destination_that_becomes_an_input_or_leads_elsewhere_while_building_is_refused() {
    let scratch = Scratch::new();
    let program = scratch.file("app/x.pap", SAYS_HI);
    let app = scratch.dir().join("app");
    let inputs = [program.clone()];
    let fingerprinted = fingerprints(&inputs);
    let out = app.join("out");
    let rustc = rustc_that_first_runs(
        scratch.dir(),
        &format!("/bin/ln -f '{}' '{}'", program.display(), out.display()),
    );
    let built = build_through(&scratch, &rustc, "app/out");
    assert_refused_naming(&built, "app/x.pap");
    assert_eq!(fingerprints(&inputs), fingerprinted);
    let linked_in = vec![
        (PathBuf::from("out"), SAYS_HI.as_bytes().to_vec()),
        (PathBuf::from("x.pap"), SAYS_HI.as_bytes().to_vec()),
    ];
    assert_eq!(tree(&app), linked_in);
    let trap = scratch.dir().join("trap");
    fs::create_dir(&trap).expect("a folder");
    fs::hard_link(&program, trap.join("out")).expect("a second name for the program");
    let elsewhere = scratch.dir().join("elsewhere");
    fs::create_dir(&elsewhere).expect("a folder");
    for (leads_to, status, said) in [
        (&trap, 64, "is the program file app/x.pap"),
        (&elsewhere, 74, "which was checked"),
    ] {
        let sub = scratch.dir().join("sub");
        fs::create_dir(&sub).expect("a real folder at the claim");
        let rustc = rustc_that_first_runs(
            scratch.dir(),
            &format!(
                "/bin/mv '{0}' '{0}-was' && /bin/ln -s '{1}' '{0}'",
                sub.display(),
                leads_to.display()
            ),
        );
        let trap_before = tree(&trap);
        let elsewhere_before = tree(&elsewhere);
        let built = build_through(&scratch, &rustc, "sub/out");
        let shown = format!(
            "sub leads to {}: {}",
            leads_to.display(),
            text(&built.stderr)
        );
        assert_eq!(built.status.code(), Some(status), "{shown}");
        assert!(text(&built.stderr).contains(said), "{shown}");
        assert_eq!(fingerprints(&inputs), fingerprinted, "{shown}");
        assert_eq!(tree(&app), linked_in, "{shown}");
        assert_eq!(tree(&trap), trap_before, "{shown}");
        assert_eq!(tree(&elsewhere), elsewhere_before, "{shown}");
        fs::remove_file(&sub).expect("the link is let go");
        fs::rename(scratch.dir().join("sub-was"), &sub).expect("the folder comes back");
        fs::remove_file(sub.join("out")).expect("the held output is let go");
        fs::remove_dir(&sub).expect("the folder is let go");
    }
}

#[test]
fn claim_holds_a_fresh_output_beside_a_folder_program_and_lets_it_go_on_drop() {
    let scratch = Scratch::new();
    let inputs = [
        scratch.file("app/main.pap", SAYS_HI),
        scratch.file("app/helper.pap", "Say \"help\".\n"),
    ];
    let fresh = scratch.dir().join("fresh");
    let fingerprinted = fingerprints(&inputs);
    let before = tree(scratch.dir());
    let claimed = claim(&inputs, Binary::Named(&fresh), None, None);
    assert!(claimed.is_ok(), "a fresh output is refused");
    assert!(fresh.exists());
    drop(claimed);
    assert_eq!(tree(scratch.dir()), before);
    assert_eq!(fingerprints(&inputs), fingerprinted);
}

#[cfg(unix)]
#[test]
fn a_folder_build_refuses_a_target_that_is_or_holds_an_input_and_builds_a_fresh_output() {
    let scratch = Scratch::new();
    let [main, helper] = folder_program(&scratch);
    let inputs = [main.clone(), helper.clone()];
    fs::hard_link(&helper, scratch.dir().join("hard")).expect("a hard link");
    std::os::unix::fs::symlink(&main, scratch.dir().join("soft")).expect("a symbolic link");
    let cache = scratch.dir().join("cache");
    fs::create_dir(&cache).expect("an empty cache folder");
    let cases: [(&str, &Path, &str); 5] = [
        ("app/main.pap", &cache, "app/main.pap"),
        ("hard", &cache, "app/helper.pap"),
        ("soft", &cache, "app/main.pap"),
        ("app", &cache, "app/main.pap"),
        ("fresh", &helper, "app/helper.pap"),
    ];
    let fingerprinted = fingerprints(&inputs);
    let before = tree(scratch.dir());
    for (output, cache, named) in cases {
        let built = build_cached(scratch.dir(), cache, &["build", "app", "-o", output]);
        let shown = format!("-o {output} with the cache {}", cache.display());
        assert_refused_naming(&built, named);
        assert_eq!(fingerprints(&inputs), fingerprinted, "{shown}");
        assert_eq!(tree(scratch.dir()), before, "{shown}");
    }
    let built = build_cached(scratch.dir(), &cache, &["build", "app", "-o", "out"]);
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    assert_eq!(greeting_of(&scratch.dir().join("out")), "big\n");
    assert_eq!(fingerprints(&inputs), fingerprinted);
}

#[cfg(unix)]
#[test]
fn two_builds_of_one_program_to_one_output_keep_the_input_and_leave_one_whole_binary() {
    let scratch = Scratch::new();
    let inputs = [scratch.file("x.pap", SAYS_HI)];
    two_builds_at_once_twenty_times(&scratch, "x.pap", &inputs, "hi\n");
}

#[cfg(unix)]
#[test]
fn two_builds_of_one_folder_program_to_one_output_keep_its_inputs_and_leave_one_whole_binary() {
    let scratch = Scratch::new();
    let inputs = folder_program(&scratch);
    two_builds_at_once_twenty_times(&scratch, "app", &inputs, "big\n");
}

#[cfg(unix)]
fn two_builds_at_once_twenty_times(
    scratch: &Scratch,
    program: &str,
    inputs: &[PathBuf],
    said: &str,
) {
    let fingerprinted = fingerprints(inputs);
    let mut left = tree(scratch.dir());
    left.push((PathBuf::from("out"), Vec::new()));
    left.sort();
    let output = scratch.dir().join("out");
    let kept = Scratch::new();
    let previous = kept.dir().join("previous");
    for round in 0..20 {
        let started: Vec<_> = (0..2)
            .map(|_| {
                bounded::started(
                    command::pappaya()
                        .current_dir(scratch.dir())
                        .env(CACHE_VARIABLE, cache())
                        .args(["build", program, "-o", "out"])
                        .stdout(std::process::Stdio::piped())
                        .stderr(std::process::Stdio::piped()),
                )
            })
            .collect();
        for child in started {
            let built = bounded::output(child);
            assert_eq!(
                built.status.code(),
                Some(0),
                "round {round}: {}",
                text(&built.stderr)
            );
        }
        assert_eq!(fingerprints(inputs), fingerprinted, "round {round}");
        assert_eq!(greeting_of(&output), said, "round {round}");
        if round > 0 {
            assert!(
                !one_file(&output, &previous),
                "round {round}: the last round's binary was written over in place"
            );
            fs::remove_file(&previous).expect("the last round's binary is let go");
        }
        fs::hard_link(&output, &previous).expect("this round's binary is held");
        let found: Vec<(PathBuf, Vec<u8>)> = tree(scratch.dir())
            .into_iter()
            .map(|(name, bytes)| {
                let kept = if name == Path::new("out") {
                    Vec::new()
                } else {
                    bytes
                };
                (name, kept)
            })
            .collect();
        assert_eq!(found, left, "round {round}");
    }
}

#[test]
fn a_program_the_check_refuses_is_reported_before_an_output_clash() {
    let scratch = Scratch::new();
    let source = "function helper() {\n}\n";
    let program = scratch.file("missing-main.papx", source);
    let built = pappaya(
        scratch.dir(),
        &["build", "missing-main.papx", "-o", "missing-main.papx"],
    );
    assert_eq!(built.status.code(), Some(3));
    let said = text(&built.stderr);
    assert!(said.contains("E0121"), "{said}");
    assert!(!said.contains("is the program file"), "{said}");
    assert_eq!(fs::read_to_string(program).expect("untouched"), source);
}

#[test]
fn an_output_that_cannot_be_written_is_a_file_error_not_a_compiler_bug() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let built = pappaya(
        scratch.dir(),
        &["build", "greet.papx", "-o", "missing/greet"],
    );
    assert_eq!(built.status.code(), Some(74), "{}", text(&built.stderr));
    assert!(text(&built.stderr).starts_with("pappaya: cannot write"));
}

#[test]
fn an_output_that_holds_the_rust_folder_is_refused_before_anything_is_made() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    fs::create_dir(scratch.dir().join("made")).expect("an existing folder");
    let before = tree(scratch.dir());
    for (folder, output) in [
        ("x/y/rust", "x/y"),
        ("x/y/rust", "x"),
        ("x/y/rust", "./x/y/"),
        ("made/rust", "made"),
    ] {
        let built = pappaya(
            scratch.dir(),
            &["build", "greet.papx", "--emit-rust", folder, "-o", output],
        );
        let said = text(&built.stderr);
        assert_eq!(built.status.code(), Some(64), "{folder} {output}: {said}");
        assert!(said.contains("holds the folder the Rust goes to"), "{said}");
        assert_eq!(tree(scratch.dir()), before, "{folder} {output}");
    }
}

#[test]
fn an_output_under_the_rust_folder_the_build_makes_is_built() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    for (folder, output) in [
        ("headout", "headout/greet"),
        ("deeper/rust", "deeper/greet"),
        ("./later", "later/../beside"),
    ] {
        let built = pappaya(
            scratch.dir(),
            &["build", "greet.papx", "--emit-rust", folder, "-o", output],
        );
        assert_eq!(
            built.status.code(),
            Some(0),
            "{folder} {output}: {}",
            text(&built.stderr)
        );
        assert!(scratch.dir().join(output).is_file(), "{output}");
        assert!(
            scratch.dir().join(folder).join("program.rs").is_file(),
            "{folder}"
        );
    }
    let refused = pappaya(
        scratch.dir(),
        &[
            "build",
            "greet.papx",
            "--emit-rust",
            "headout2",
            "-o",
            "headout2/sub/greet",
        ],
    );
    let said = text(&refused.stderr);
    assert_eq!(refused.status.code(), Some(74), "{said}");
    assert!(said.contains("cannot write headout2/sub/greet"), "{said}");
    assert!(!scratch.dir().join("headout2").exists());
}

#[cfg(unix)]
#[test]
fn a_missing_rust_folder_named_through_a_link_holds_the_output_beside_it() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    fs::create_dir(scratch.dir().join("real")).expect("a folder");
    std::os::unix::fs::symlink(scratch.dir().join("real"), scratch.dir().join("alias"))
        .expect("a link to it");
    let built = pappaya(
        scratch.dir(),
        &[
            "build",
            "greet.papx",
            "--emit-rust",
            "alias/absent",
            "-o",
            "real/absent/greet",
        ],
    );
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    assert!(scratch.dir().join("real/absent/greet").is_file());
    assert!(scratch.dir().join("real/absent/program.rs").is_file());
    let one_name = volume_reads_case_as_one_name(&scratch);
    let cased = pappaya(
        scratch.dir(),
        &[
            "build",
            "greet.papx",
            "--emit-rust",
            "PappayaAbsent",
            "-o",
            "pappayaabsent/program.rs",
        ],
    );
    let said = text(&cased.stderr);
    let expected = if one_name { Some(64) } else { Some(74) };
    assert_eq!(cased.status.code(), expected, "{said}");
    assert!(!scratch.dir().join("PappayaAbsent").exists(), "{said}");
    assert!(!scratch.dir().join("pappayaabsent").exists(), "{said}");
}

#[test]
fn a_usage_error_the_arguments_show_is_64_before_anything_is_made() {
    let scratch = Scratch::new();
    let program = scratch.file("greet.papx", GREETING);
    let cargo = scratch.file("Cargo.toml", "[package]\n");
    let cases: [(&[&str], &str); 5] = [
        (
            &["-o", "no-such-parent/new.papx"],
            "would be a Pappaya file",
        ),
        (
            &["-o", "greet.papx", "--emit-rust", "Cargo.toml"],
            "is the program file",
        ),
        (
            &[
                "-o",
                "Cargo.toml/rust/program.rs",
                "--emit-rust",
                "Cargo.toml/rust",
            ],
            "would be written twice",
        ),
        (
            &["-o", "Cargo.toml/rust", "--emit-rust", "Cargo.toml/rust"],
            "is the folder the Rust goes to",
        ),
        (
            &[
                "-o",
                "missing/deeper/program.rs",
                "--emit-rust",
                "missing/deeper",
            ],
            "would be written twice",
        ),
    ];
    for (arguments, said) in cases {
        let before = tree(scratch.dir());
        let mut command = vec!["build", "greet.papx"];
        command.extend_from_slice(arguments);
        let built = pappaya(scratch.dir(), &command);
        let shown = format!("{arguments:?}: {}", text(&built.stderr));
        assert_eq!(built.status.code(), Some(64), "{shown}");
        assert!(text(&built.stderr).contains(said), "{shown}");
        assert_eq!(tree(scratch.dir()), before, "{shown}");
    }
    assert_eq!(fs::read_to_string(program).expect("untouched"), GREETING);
    assert_eq!(fs::read_to_string(cargo).expect("untouched"), "[package]\n");
}

#[test]
fn a_parent_that_is_a_file_is_a_file_error_when_no_clash_is_known() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    scratch.file("Cargo.toml", "[package]\n");
    let before = tree(scratch.dir());
    let built = pappaya(
        scratch.dir(),
        &[
            "build",
            "greet.papx",
            "--emit-rust",
            "Cargo.toml/\u{a7ce}",
            "-o",
            "Cargo.toml/\u{a7cf}/program.rs",
        ],
    );
    assert_eq!(built.status.code(), Some(74), "{}", text(&built.stderr));
    assert!(text(&built.stderr).starts_with("pappaya: cannot make"));
    assert_eq!(tree(scratch.dir()), before);
}

#[cfg(unix)]
fn identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(path)
        .ok()
        .map(|found| (found.dev(), found.ino()))
}

#[cfg(not(unix))]
fn identity(path: &Path) -> Option<PathBuf> {
    fs::canonicalize(path).ok()
}

#[cfg(target_os = "macos")]
fn data_volume_spellings(canonical: &Path) -> [String; 2] {
    let volume = Path::new("/System/Volumes/Data");
    let (outside, inside) = match canonical.strip_prefix(volume) {
        Ok(rest) => (Path::new("/").join(rest), canonical.to_path_buf()),
        Err(_) => (
            canonical.to_path_buf(),
            volume.join(canonical.strip_prefix("/").expect("an absolute place")),
        ),
    };
    [outside.display().to_string(), inside.display().to_string()]
}

fn spellings_of(scratch: &Scratch, name: &str) -> Vec<String> {
    let real = scratch.dir().join(name);
    let canonical = fs::canonicalize(&real).expect("the named place");
    let mut spellings = vec![
        name.to_string(),
        format!("./{name}"),
        format!("sub/../{name}"),
        format!("{name}/"),
        format!("{name}//"),
        canonical.display().to_string(),
        name.to_uppercase(),
        name.to_lowercase(),
    ];
    #[cfg(target_os = "macos")]
    let volume_spellings = data_volume_spellings(&canonical);
    #[cfg(target_os = "macos")]
    spellings.extend(volume_spellings.iter().cloned());
    #[cfg(unix)]
    {
        let link = format!("link-to-{name}");
        let _ = std::os::unix::fs::symlink(&real, scratch.dir().join(&link));
        spellings.push(link);
    }
    let place = identity(&real);
    spellings
        .retain(|spelling| identity(&scratch.dir().join(spelling.trim_end_matches('/'))) == place);
    spellings.sort();
    spellings.dedup();
    #[cfg(target_os = "macos")]
    assert!(
        volume_spellings
            .iter()
            .all(|spelling| spellings.contains(spelling)),
        "both {volume_spellings:?} must be kept: {spellings:?}"
    );
    spellings
}

fn every_pair_of_spellings_is_one_destination(make: impl Fn(&Path)) {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    fs::create_dir(scratch.dir().join("sub")).expect("a folder to step out of");
    make(&scratch.dir().join("Place"));
    let spellings = spellings_of(&scratch, "Place");
    assert!(spellings.len() >= 6, "{spellings:?}");
    for folder in &spellings {
        for output in &spellings {
            let before = tree(scratch.dir());
            let built = pappaya(
                scratch.dir(),
                &[
                    "build",
                    "greet.papx",
                    "--emit-rust",
                    &format!("{}/rust", folder.trim_end_matches('/')),
                    "-o",
                    &format!("{output}/rust/program.rs"),
                ],
            );
            let shown = format!("{folder} and {output}: {}", text(&built.stderr));
            assert_eq!(built.status.code(), Some(64), "{shown}");
            assert!(
                text(&built.stderr).contains("would be written twice"),
                "{shown}"
            );
            assert_eq!(tree(scratch.dir()), before, "{shown}");
        }
    }
}

#[test]
fn every_spelling_of_an_existing_file_above_two_destinations_is_one_place() {
    every_pair_of_spellings_is_one_destination(|place| {
        fs::write(place, "[package]\n").expect("a file");
    });
}

#[test]
fn every_spelling_of_an_existing_folder_above_two_destinations_is_one_place() {
    every_pair_of_spellings_is_one_destination(|place| {
        fs::create_dir(place).expect("a folder");
    });
}

#[test]
fn a_folder_as_the_binary_is_a_file_error_before_rustc_is_sought() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    fs::create_dir(scratch.dir().join("examples")).expect("a folder");
    let built_with = |output: &str| {
        command::pappaya()
            .current_dir(scratch.dir())
            .env(CACHE_VARIABLE, cache())
            .env(RUSTC_VARIABLE, scratch.dir().join("no-such-rustc"))
            .args(["build", "greet.papx", "-o", output, "--allow-other-rustc"])
            .output()
            .expect("pappaya starts")
    };
    let before = tree(scratch.dir());
    for output in ["examples", "examples/", "./examples"] {
        let built = built_with(output);
        let said = text(&built.stderr);
        assert_eq!(built.status.code(), Some(74), "-o {output}: {said}");
        assert!(said.contains("it is a folder"), "-o {output}: {said}");
        assert_eq!(tree(scratch.dir()), before, "-o {output}");
    }
    let built = built_with("greet");
    assert_eq!(built.status.code(), Some(69), "{}", text(&built.stderr));
}

#[test]
fn a_path_the_system_cannot_walk_is_a_file_error_before_rustc_is_sought() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    scratch.file("Cargo.toml", "[package]\n");
    scratch.file("README.md", "read me\n");
    fs::create_dir(scratch.dir().join("examples")).expect("a folder");
    let built_with = |output: &str| {
        command::pappaya()
            .current_dir(scratch.dir())
            .env(CACHE_VARIABLE, cache())
            .env(RUSTC_VARIABLE, "/pappaya-no-rustc")
            .args(["build", "greet.papx", "-o", output, "--allow-other-rustc"])
            .output()
            .expect("pappaya starts")
    };
    let before = tree(scratch.dir());
    for (output, said) in [
        ("Cargo.toml/../README.md", "Cargo.toml is not a folder"),
        ("missing/../README.md", "missing does not exist"),
        ("README.md/", "the name ends as a folder's does"),
        ("README.md/.", "the name ends as a folder's does"),
    ] {
        let built = built_with(output);
        let shown = format!("-o {output}: {}", text(&built.stderr));
        assert_eq!(built.status.code(), Some(74), "{shown}");
        assert!(
            text(&built.stderr).starts_with(&format!("pappaya: cannot write {output}: {said}")),
            "{shown}"
        );
        assert_eq!(tree(scratch.dir()), before, "{shown}");
    }
    for output in ["examples/../greet-binary", "./greet-binary"] {
        let built = built_with(output);
        assert_eq!(
            built.status.code(),
            Some(69),
            "-o {output}: {}",
            text(&built.stderr)
        );
        assert_eq!(tree(scratch.dir()), before, "-o {output}");
    }
}

#[test]
fn a_relative_cache_folder_works_from_any_folder() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let built = command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, "cache")
        .args(["build", "greet.papx", "-o", "greet"])
        .output()
        .expect("pappaya starts");
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    assert!(scratch.dir().join("cache").is_dir());
}

#[test]
fn without_a_cache_folder_the_runtime_is_built_for_this_build_only() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let built = command::pappaya()
        .current_dir(scratch.dir())
        .env_remove(CACHE_VARIABLE)
        .env_remove("HOME")
        .env_remove("XDG_CACHE_HOME")
        .env(RUSTC_VARIABLE, real_rustc())
        .args(["build", "greet.papx", "-o", "greet", "--allow-other-rustc"])
        .output()
        .expect("pappaya starts");
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    let ran = Command::new(scratch.dir().join("greet"))
        .arg("Ada")
        .output()
        .expect("the binary starts");
    assert_eq!(text(&ran.stdout), "Hello, Ada.\n");
}

#[test]
fn an_output_that_would_be_a_pappaya_file_is_refused() {
    let scratch = Scratch::new();
    scratch.file("a.papx.papx", GREETING);
    let other = scratch.file("a.papx", "another program");
    let kept = scratch.file("kept.pap", "an exact English program");
    let built = pappaya(scratch.dir(), &["build", "a.papx.papx"]);
    assert_eq!(built.status.code(), Some(64));
    assert!(text(&built.stderr).contains("would be a Pappaya file"));
    for named in [
        "a.papx",
        "kept.pap",
        "new.papx",
        "SHOUT.PAPX",
        "Kept.Pap",
        ".papx",
        ".PAP",
    ] {
        let built = pappaya(scratch.dir(), &["build", "a.papx.papx", "-o", named]);
        assert_eq!(built.status.code(), Some(64), "-o {named}");
        assert!(text(&built.stderr).contains("would be a Pappaya file"));
    }
    assert_eq!(
        fs::read_to_string(other).expect("untouched"),
        "another program"
    );
    assert_eq!(
        fs::read_to_string(kept).expect("untouched"),
        "an exact English program"
    );
    for never in ["new.papx", "SHOUT.PAPX", ".papx", ".PAP"] {
        assert!(!scratch.dir().join(never).exists(), "{never}");
    }
}

#[cfg(unix)]
#[test]
fn a_hard_link_to_the_program_is_the_program() {
    let scratch = Scratch::new();
    let program = scratch.file("a.papx", GREETING);
    fs::hard_link(&program, scratch.dir().join("alias")).expect("a hard link");
    let built = pappaya(scratch.dir(), &["build", "a.papx", "-o", "alias"]);
    assert_eq!(built.status.code(), Some(64));
    assert!(text(&built.stderr).contains("is the program file"));
    let emitted = scratch.dir().join("rust");
    fs::create_dir(&emitted).expect("a folder");
    fs::hard_link(&program, emitted.join(PROGRAM_FILE)).expect("a hard link");
    let built = pappaya(
        scratch.dir(),
        &["build", "a.papx", "-o", "a", "--emit-rust", "rust"],
    );
    assert_eq!(built.status.code(), Some(64));
    assert_eq!(fs::read_to_string(program).expect("untouched"), GREETING);
}

#[test]
fn the_binary_and_the_emitted_rust_never_share_a_file() {
    let scratch = Scratch::new();
    scratch.file("a.papx", GREETING);
    let built = pappaya(
        scratch.dir(),
        &[
            "build",
            "a.papx",
            "-o",
            "rust/program.rs",
            "--emit-rust",
            "rust",
        ],
    );
    assert_eq!(built.status.code(), Some(64));
    assert!(text(&built.stderr).contains("would be written twice"));
    assert!(!scratch.dir().join("rust").exists());
}

#[test]
fn an_output_that_is_the_rust_folder_is_refused_before_anything_is_written() {
    let scratch = Scratch::new();
    scratch.file("a.papx", GREETING);
    for (output, folder) in [
        ("rust", "rust"),
        ("rust", "./rust/"),
        ("./rust", "rust/../rust"),
    ] {
        let built = pappaya(
            scratch.dir(),
            &["build", "a.papx", "-o", output, "--emit-rust", folder],
        );
        assert_eq!(
            built.status.code(),
            Some(64),
            "-o {output} --emit-rust {folder}"
        );
        assert!(text(&built.stderr).contains("is the folder the Rust goes to"));
        assert!(!scratch.dir().join("rust").exists());
    }
}

type Damage = fn(&Path);

#[test]
fn a_runtime_damaged_in_its_cache_folder_is_built_again() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let cache = scratch.dir().join("cache");
    let build = |output: &str| {
        command::pappaya()
            .current_dir(scratch.dir())
            .env(CACHE_VARIABLE, &cache)
            .args(["build", "greet.papx", "-o", output])
            .output()
            .expect("pappaya starts")
    };
    let first = build("first");
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stderr));
    let library = one_runtime_and_its_lock(&cache);
    let damages: [(&str, Damage); 6] = [
        ("gone", |library| {
            fs::remove_file(library).expect("the library goes")
        }),
        ("empty", |library| {
            fs::write(library, "").expect("the library empties")
        }),
        ("garbage", |library| {
            fs::write(library, "not an archive").expect("the library is overwritten")
        }),
        ("header-only", |library| {
            fs::write(library, "!<arch>\n").expect("the library is cut to its header")
        }),
        ("cut-in-half", |library| {
            let bytes = fs::read(library).expect("the library");
            fs::write(library, &bytes[..bytes.len() / 2]).expect("the library is cut")
        }),
        ("one-byte-changed", |library| {
            let mut bytes = fs::read(library).expect("the library");
            let middle = bytes.len() / 2;
            bytes[middle] ^= 0xff;
            fs::write(library, bytes).expect("the library is changed")
        }),
    ];
    for (output, damage) in damages {
        damage(&library);
        let built = build(output);
        assert_eq!(
            built.status.code(),
            Some(0),
            "{output}: {}",
            text(&built.stderr)
        );
        let ran = Command::new(scratch.dir().join(output))
            .arg("Ada")
            .output()
            .expect("the binary starts");
        assert_eq!(text(&ran.stdout), "Hello, Ada.\n");
        assert_eq!(one_runtime_and_its_lock(&cache), library);
    }
}

fn damaged_runtime(scratch: &Scratch, cache: &Path) -> PathBuf {
    let first = command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, cache)
        .args(["build", "greet.papx", "-o", "first"])
        .output()
        .expect("pappaya starts");
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stderr));
    let library = one_runtime_and_its_lock(cache);
    let bytes = fs::read(&library).expect("the library");
    fs::write(&library, &bytes[..bytes.len() / 2]).expect("the library is cut");
    library.parent().expect("the runtime folder").to_path_buf()
}

#[test]
fn a_program_or_output_in_a_damaged_runtime_entry_is_refused_and_kept() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let cache = scratch.dir().join("cache");
    let entry = damaged_runtime(&scratch, &cache);
    fs::write(entry.join("input.papx"), GREETING).expect("a program in the entry");
    fs::create_dir(entry.join("rust")).expect("a Rust folder in the entry");
    fs::write(entry.join("rust").join(PROGRAM_FILE), "older Rust").expect("an older file");
    fs::write(entry.join("rust").join("notes.txt"), "notes").expect("a file of the user's");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&entry, scratch.dir().join("linked")).expect("a link to the entry");
    let entry_name = entry
        .file_name()
        .expect("a name")
        .to_string_lossy()
        .into_owned();
    let input = format!("cache/{entry_name}/input.papx");
    let rust = format!("cache/{entry_name}/rust");
    let inside = format!("cache/{entry_name}/greet");
    let lock = format!("cache/{entry_name}.lock");
    let mut cases: Vec<[&str; 6]> = vec![
        ["build", &input, "--emit-rust", &rust, "-o", "out"],
        ["build", &input, "--emit-rust", "elsewhere", "-o", "out"],
        ["build", "greet.papx", "--emit-rust", &rust, "-o", "out"],
        [
            "build",
            "greet.papx",
            "--emit-rust",
            "elsewhere",
            "-o",
            &inside,
        ],
    ];
    cases.push([
        "build",
        "greet.papx",
        "--emit-rust",
        "elsewhere",
        "-o",
        &lock,
    ]);
    if cfg!(unix) {
        cases.push([
            "build",
            "greet.papx",
            "--emit-rust",
            "elsewhere",
            "-o",
            "linked/out",
        ]);
    }
    let lock_before = fs::read(cache.join(format!("{entry_name}.lock"))).expect("the lock");
    let before = tree(&entry);
    for case in cases {
        let built = command::pappaya()
            .current_dir(scratch.dir())
            .env(CACHE_VARIABLE, &cache)
            .args(case)
            .output()
            .expect("pappaya starts");
        let said = text(&built.stderr);
        assert_eq!(built.status.code(), Some(64), "{case:?}: {said}");
        let reason = if case.iter().any(|argument| argument.ends_with(".lock")) {
            "pappaya's runtime lock"
        } else {
            "is in the runtime cache entry"
        };
        assert!(said.contains(reason), "{case:?}: {said}");
        assert_eq!(tree(&entry), before, "{case:?}");
        assert!(!scratch.dir().join("out").exists(), "{case:?}");
        assert!(!scratch.dir().join("elsewhere").exists(), "{case:?}");
        assert_eq!(
            fs::read(cache.join(format!("{entry_name}.lock"))).expect("the lock"),
            lock_before,
            "{case:?}"
        );
    }
    fs::create_dir(cache.join("runtime-tools")).expect("a folder of the user's in the cache");
    let beside = command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, &cache)
        .env(RUSTC_VARIABLE, "/pappaya-no-rustc")
        .args([
            "build",
            "greet.papx",
            "-o",
            "cache/runtime-tools/out",
            "--allow-other-rustc",
        ])
        .output()
        .expect("pappaya starts");
    assert_eq!(beside.status.code(), Some(69), "{}", text(&beside.stderr));
}

#[test]
fn a_damaged_runtime_holding_a_file_the_cache_did_not_make_is_not_removed() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let cache = scratch.dir().join("cache");
    let entry = damaged_runtime(&scratch, &cache);
    fs::write(entry.join("notes.txt"), "notes").expect("a file of the user's");
    let before = tree(&entry);
    let build = |output: &str| {
        command::pappaya()
            .current_dir(scratch.dir())
            .env(CACHE_VARIABLE, &cache)
            .args(["build", "greet.papx", "-o", output])
            .output()
            .expect("pappaya starts")
    };
    let refused = build("second");
    let said = text(&refused.stderr);
    assert_eq!(refused.status.code(), Some(74), "{said}");
    assert!(said.contains("the cache did not make"), "{said}");
    assert!(said.contains("notes.txt"), "{said}");
    assert_eq!(tree(&entry), before);
    assert!(!scratch.dir().join("second").exists());
    fs::remove_file(entry.join("notes.txt")).expect("the user moves the file out");
    let repaired = build("third");
    assert_eq!(
        repaired.status.code(),
        Some(0),
        "{}",
        text(&repaired.stderr)
    );
}

#[test]
fn a_runtime_source_holding_other_bytes_is_not_the_cache_s_own() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let cache = scratch.dir().join("cache");
    let entry = damaged_runtime(&scratch, &cache);
    fs::write(entry.join("context.rs"), "the user's own notes\n").expect("the user's bytes");
    let before = tree(&entry);
    let refused = command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, &cache)
        .args(["build", "greet.papx", "-o", "second"])
        .output()
        .expect("pappaya starts");
    let said = text(&refused.stderr);
    assert_eq!(refused.status.code(), Some(74), "{said}");
    assert!(said.contains("the cache did not make"), "{said}");
    assert!(said.contains("context.rs"), "{said}");
    assert_eq!(tree(&entry), before);
    assert!(!scratch.dir().join("second").exists());
}

#[cfg(unix)]
fn built_past_the_runtime_guard(scratch: &Scratch, cache: &Path, args: &[&str]) -> Output {
    command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, cache)
        .env(RUSTC_VARIABLE, "/pappaya-no-rustc")
        .args(["build", "greet.papx"])
        .args(args)
        .arg("--allow-other-rustc")
        .output()
        .expect("pappaya starts")
}

#[cfg(unix)]
#[test]
fn a_link_inside_a_runtime_folder_is_refused_even_when_it_points_outside() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let target = scratch.file("target.txt", "outside the cache\n");
    let cache = scratch.dir().join("cache");
    let current = "runtime-0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    for name in ["runtime-0123456789abcdef", current] {
        let entry = cache.join(name);
        fs::create_dir_all(&entry).expect("a runtime folder");
        let link = entry.join("out");
        std::os::unix::fs::symlink(&target, &link).expect("a link to a file outside the cache");
        let built = built_past_the_runtime_guard(
            &scratch,
            &cache,
            &[
                "--emit-rust",
                "elsewhere",
                "-o",
                &format!("cache/{name}/out"),
            ],
        );
        let said = text(&built.stderr);
        assert_eq!(built.status.code(), Some(64), "{name}: {said}");
        assert!(said.contains("is in the runtime cache entry"), "{said}");
        assert_eq!(fs::read_link(&link).expect("still a link"), target);
        assert_eq!(
            fs::read_to_string(&target).expect("the target"),
            "outside the cache\n"
        );
        assert!(!scratch.dir().join("elsewhere").exists());
        let outside = scratch.dir().join(format!("outside-{name}"));
        fs::create_dir(&outside).expect("a folder outside the cache");
        std::os::unix::fs::symlink(&outside, entry.join("sub")).expect("a link to it");
        let through = built_past_the_runtime_guard(
            &scratch,
            &cache,
            &["-o", &format!("cache/{name}/sub/out")],
        );
        let said = text(&through.stderr);
        assert_eq!(through.status.code(), Some(64), "{name}: {said}");
        assert!(said.contains("is in the runtime cache entry"), "{said}");
        assert_eq!(fs::read_dir(&outside).expect("outside").count(), 0);
        let lock = format!("cache/{name}.lock");
        let locked = built_past_the_runtime_guard(&scratch, &cache, &["-o", &lock]);
        let said = text(&locked.stderr);
        assert_eq!(locked.status.code(), Some(64), "{name}: {said}");
        assert!(said.contains("pappaya's runtime lock"), "{said}");
        assert!(!scratch.dir().join(&lock).exists());
    }
    let entry = cache.join(current);
    std::os::unix::fs::symlink(entry.join("sub"), scratch.dir().join("into-sub")).expect("a link");
    let suffixed = built_past_the_runtime_guard(
        &scratch,
        &cache,
        &["-o", &format!("cache/{current}/out.papx")],
    );
    let said = text(&suffixed.stderr);
    assert_eq!(suffixed.status.code(), Some(64), "{said}");
    assert!(said.contains("would be a Pappaya file"), "{said}");
    let past = built_past_the_runtime_guard(&scratch, &cache, &["-o", "into-sub/out"]);
    assert_eq!(past.status.code(), Some(69), "{}", text(&past.stderr));
}

#[cfg(unix)]
#[test]
fn setting_a_damaged_runtime_aside_never_replaces_a_file_already_named_for_it() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let cache = scratch.dir().join("cache");
    let entry = damaged_runtime(&scratch, &cache);
    fs::rename(&entry, scratch.dir().join("moved-out")).expect("the runtime moves out");
    fs::write(&entry, "a file where the runtime was\n").expect("a file at the entry");
    let built = Command::new("/bin/sh")
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, &cache)
        .arg("-c")
        .arg("printf 'keep me\\n' > \"$PAPPAYA_CACHE_DIR/damaged-$$-0\"; echo $$; exec \"$0\" build greet.papx -o second")
        .arg(env!("CARGO_BIN_EXE_pappaya"))
        .output()
        .expect("sh starts");
    let said = text(&built.stderr);
    assert_eq!(built.status.code(), Some(74), "{said}");
    assert!(said.contains("the cache did not make"), "{said}");
    let shell = text(&built.stdout).trim().to_string();
    assert_eq!(
        fs::read_to_string(cache.join(format!("damaged-{shell}-0"))).expect("the file is kept"),
        "keep me\n"
    );
    assert_eq!(
        fs::read_to_string(&entry).expect("the entry is put back"),
        "a file where the runtime was\n"
    );
    let names = cache_entries(&cache);
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(!scratch.dir().join("second").exists());
}

#[test]
fn another_spelling_of_an_emitted_file_is_still_a_clash() {
    let scratch = Scratch::new();
    scratch.file("a.papx", GREETING);
    fs::create_dir(scratch.dir().join("crates")).expect("a folder");
    for output in [
        "crates/../rust/program.rs",
        "missing/../rust/program.rs",
        "./rust/./program.rs",
    ] {
        let built = command::pappaya()
            .current_dir(scratch.dir())
            .env(CACHE_VARIABLE, cache())
            .env(RUSTC_VARIABLE, scratch.dir().join("no-such-rustc"))
            .args([
                "build",
                "a.papx",
                "-o",
                output,
                "--emit-rust",
                "rust",
                "--allow-other-rustc",
            ])
            .output()
            .expect("pappaya starts");
        assert_eq!(built.status.code(), Some(64), "-o {output}");
        assert!(text(&built.stderr).contains("would be written twice"));
        assert!(!scratch.dir().join("rust").exists());
    }
}

fn tree(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in fs::read_dir(&current).expect("a folder") {
            let entry_path = entry.expect("an entry").path();
            let relative = entry_path
                .strip_prefix(folder)
                .expect("inside")
                .to_path_buf();
            if entry_path.is_dir() {
                pending.push(entry_path);
                found.push((relative, Vec::new()));
            } else {
                found.push((relative, fs::read(&entry_path).expect("a file")));
            }
        }
    }
    found.sort();
    found
}

#[cfg(unix)]
fn one_file(one: &Path, other: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let (one, other) = (
        fs::metadata(one).expect("a file"),
        fs::metadata(other).expect("a file"),
    );
    one.dev() == other.dev() && one.ino() == other.ino()
}

#[cfg(not(unix))]
fn one_file(one: &Path, other: &Path) -> bool {
    fs::canonicalize(one).expect("a file") == fs::canonicalize(other).expect("a file")
}

const SENTINEL_MAP: &str = "sentinel map";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Expected {
    Either,
    Built,
    Refused,
}

fn refused_whole_or_built_apart(scratch: &Scratch, named_folder: &Path, named_output: &Path) {
    outcome_of_two_names(scratch, named_folder, named_output, Expected::Either);
}

fn outcome_of_two_names(
    scratch: &Scratch,
    named_folder: &Path,
    named_output: &Path,
    expected: Expected,
) {
    let folder = scratch.dir().join(named_folder);
    let output = scratch.dir().join(named_output);
    fs::create_dir_all(&folder).expect("the Rust folder");
    fs::write(folder.join(MAP_FILE), SENTINEL_MAP).expect("a map");
    if let Some(parent) = output.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let before = tree(scratch.dir());
    let built = command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, cache())
        .arg("build")
        .arg("a.papx")
        .arg("--emit-rust")
        .arg(named_folder)
        .arg("-o")
        .arg(named_output)
        .output()
        .expect("pappaya starts");
    let said = text(&built.stderr);
    let shown = format!("--emit-rust {folder:?} -o {output:?}: {said}");
    match built.status.code() {
        Some(64) if expected != Expected::Built => {
            assert!(
                said.contains("would be written twice")
                    || said.contains("is the folder the Rust goes to"),
                "{shown}"
            );
            assert_eq!(
                fs::read_to_string(folder.join(MAP_FILE)).expect("the map"),
                SENTINEL_MAP,
                "{shown}"
            );
            assert_eq!(tree(scratch.dir()), before, "{shown}");
        }
        Some(0) if expected != Expected::Refused => {
            let rust = folder.join(PROGRAM_FILE);
            for emitted in [PROGRAM_FILE, MAP_FILE, SHIM_FILE] {
                assert!(!one_file(&folder.join(emitted), &output), "{shown}");
            }
            assert!(
                fs::read_to_string(&rust)
                    .expect("the Rust")
                    .contains("pub fn start_"),
                "{shown}"
            );
            assert!(
                fs::read_to_string(folder.join(MAP_FILE))
                    .expect("the map")
                    .starts_with("pappaya source map 1\n"),
                "{shown}"
            );
            let ran = Command::new(&output)
                .arg("Ada")
                .output()
                .expect("the binary runs");
            assert_eq!(text(&ran.stdout), "Hello, Ada.\n", "{shown}");
            assert!(ran.status.success(), "{:?}: {shown}", ran.status);
        }
        other => panic!("{other:?} is not an outcome {expected:?} allows, for {shown}"),
    }
}

fn volume_reads_case_as_one_name(scratch: &Scratch) -> bool {
    let lower = scratch.file("case-probe", "probe");
    let upper = scratch.dir().join("CASE-PROBE");
    let one = upper.exists() && one_file(&lower, &upper);
    fs::remove_file(lower).expect("the probe goes");
    one
}

#[test]
fn the_volume_decides_whether_two_cases_of_a_name_are_one_file() {
    let scratch = Scratch::new();
    scratch.file("a.papx", GREETING);
    let expected = if volume_reads_case_as_one_name(&scratch) {
        Expected::Refused
    } else {
        Expected::Built
    };
    outcome_of_two_names(
        &scratch,
        Path::new("rust"),
        Path::new("rust/PROGRAM.rs"),
        expected,
    );
}

#[test]
fn two_spellings_of_one_place_are_refused_together_or_built_as_two_files() {
    let apart = Scratch::new();
    apart.file("a.papx", GREETING);
    outcome_of_two_names(
        &apart,
        Path::new("rust"),
        Path::new("apart/program.rs"),
        Expected::Built,
    );
    let cases: [(&str, &str); 10] = [
        ("caf\u{e9}", "cafe\u{301}/program.rs"),
        ("\u{3c3}", "\u{3a3}/program.rs"),
        ("\u{3c3}", "\u{3c2}/program.rs"),
        ("\u{a7ce}", "\u{a7cf}/program.rs"),
        ("i\u{307}", "\u{130}/program.rs"),
        ("stra\u{df}e", "STRASSE/program.rs"),
        ("k", "\u{212a}/program.rs"),
        ("rust", "rust/PROGRAM.rs"),
        ("rust", "Rust/Main.RS"),
        ("rust", "RUST"),
    ];
    for (folder, output) in cases {
        let scratch = Scratch::new();
        scratch.file("a.papx", GREETING);
        refused_whole_or_built_apart(&scratch, Path::new(folder), Path::new(output));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_folder_named_through_the_data_volume_is_the_same_folder() {
    let scratch = Scratch::new();
    scratch.file("a.papx", GREETING);
    let canonical = fs::canonicalize(scratch.dir()).expect("the scratch folder");
    let volume = Path::new("/System/Volumes/Data");
    let (real, data) = match canonical.strip_prefix(volume) {
        Ok(inside) => (Path::new("/").join(inside), canonical.clone()),
        Err(_) => (
            canonical.clone(),
            volume.join(canonical.strip_prefix("/").expect("an absolute folder")),
        ),
    };
    assert!(
        one_file(&real, &data),
        "{} is {}",
        data.display(),
        real.display()
    );
    outcome_of_two_names(
        &scratch,
        &data.join("rust"),
        &real.join("rust").join(PROGRAM_FILE),
        Expected::Refused,
    );
}

#[cfg(unix)]
#[test]
fn emitted_files_that_are_links_to_one_another_are_refused() {
    use std::os::unix::fs::symlink;
    let scratch = Scratch::new();
    scratch.file("a.papx", GREETING);
    let rust = scratch.dir().join("rust");
    fs::create_dir(&rust).expect("the Rust folder");
    symlink(SHIM_FILE, rust.join(PROGRAM_FILE)).expect("a dangling link");
    symlink(
        scratch.dir().join("rust/program.rs"),
        scratch.dir().join("out"),
    )
    .expect("a link");
    for output in ["greet", "out"] {
        let built = pappaya(
            scratch.dir(),
            &["build", "a.papx", "-o", output, "--emit-rust", "rust"],
        );
        assert_eq!(built.status.code(), Some(64), "-o {output}");
        assert!(text(&built.stderr).contains("would be written twice"));
        assert!(!rust.join(SHIM_FILE).exists(), "-o {output}");
        assert!(!rust.join(MAP_FILE).exists(), "-o {output}");
    }
    assert_eq!(
        fs::read_link(rust.join(PROGRAM_FILE)).expect("the link is kept"),
        Path::new(SHIM_FILE)
    );
    fs::write(rust.join(SHIM_FILE), "kept").expect("the link's target");
    let built = pappaya(
        scratch.dir(),
        &["build", "a.papx", "-o", "greet", "--emit-rust", "rust"],
    );
    assert_eq!(built.status.code(), Some(64));
    assert_eq!(
        fs::read_to_string(rust.join(SHIM_FILE)).expect("untouched"),
        "kept"
    );
}

#[test]
fn an_empty_temporary_or_cache_folder_means_the_defaults() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let built = command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, "")
        .env("TMPDIR", "")
        .env("HOME", scratch.dir())
        .env(RUSTC_VARIABLE, real_rustc())
        .args(["build", "greet.papx", "-o", "greet", "--allow-other-rustc"])
        .output()
        .expect("pappaya starts");
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    assert!(scratch.dir().join("greet").is_file());
}

fn example_programs() -> Vec<PathBuf> {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut programs: Vec<PathBuf> = fs::read_dir(&examples)
        .expect("the examples folder")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "papx")
        })
        .collect();
    programs.sort();
    programs
}

#[cfg(unix)]
fn recorded_arguments(file: &Path) -> Vec<String> {
    let recorded = fs::read(file).expect("the recorded generated-Rust compile");
    recorded
        .split(|byte| *byte == 0)
        .filter(|argument| !argument.is_empty())
        .map(|argument| String::from_utf8(argument.to_vec()).expect("a UTF-8 argument"))
        .collect()
}

#[cfg(unix)]
fn denying_warnings(recorded: &[String], emitted: &Path, library: &Path) -> Vec<String> {
    let mut replayed = Vec::with_capacity(recorded.len());
    let (mut caps, mut sources) = (0, 0);
    let mut arguments = recorded.iter().peekable();
    while let Some(argument) = arguments.next() {
        let next = arguments.peek().map(|next| next.as_str());
        if argument == LINT_CAP[0] && next == Some(LINT_CAP[1]) {
            arguments.next();
            replayed.extend(["-D".to_string(), "warnings".to_string()]);
            caps += 1;
        } else if argument == "-o" {
            arguments.next();
            replayed.extend(["-o".to_string(), library.display().to_string()]);
        } else if argument.ends_with(&format!("/{PROGRAM_FILE}")) {
            replayed.push(emitted.display().to_string());
            sources += 1;
        } else {
            replayed.push(argument.clone());
        }
    }
    assert_eq!((caps, sources), (1, 1), "{recorded:#?}");
    replayed
}

#[cfg(unix)]
#[test]
fn the_generated_rust_of_every_example_compiles_with_warnings_denied() {
    let scratch = Scratch::new();
    let recorded = scratch.dir().join("generated-rust-compile");
    let recording = recording_rustc_finishing(
        scratch.dir(),
        &format!(
            "case \"$*\" in *'--crate-name {PROGRAM_CRATE}'*) printf '%s\\0' \"$@\" > '{}' ;; esac\n{RUN_THE_REAL_RUSTC}",
            recorded.display()
        ),
    );
    fs::write(&recording.gate, "").expect("the gate opens");
    let cache = scratch.dir().join("cache");
    let programs = example_programs();
    assert!(!programs.is_empty(), "no programs in examples");
    for program in programs {
        let name = program
            .file_stem()
            .expect("a program name")
            .to_string_lossy()
            .into_owned();
        let rust = scratch.dir().join(format!("{name}-rust"));
        let built = command::pappaya()
            .current_dir(scratch.dir())
            .env(CACHE_VARIABLE, &cache)
            .env(RUSTC_VARIABLE, &recording.rustc)
            .arg("build")
            .arg(&program)
            .arg("-o")
            .arg(scratch.dir().join(&name))
            .arg("--emit-rust")
            .arg(&rust)
            .arg("--allow-other-rustc")
            .output()
            .expect("pappaya starts");
        assert_eq!(
            built.status.code(),
            Some(0),
            "{name}: {}",
            text(&built.stderr)
        );
        let replayed = denying_warnings(
            &recorded_arguments(&recorded),
            &rust.join(PROGRAM_FILE),
            &rust.join(format!("lib{PROGRAM_CRATE}.rlib")),
        );
        fs::remove_file(&recorded).expect("the record is used once");
        let compiled = pappaya_rust::build::quiet_rustc(real_rustc().as_os_str())
            .args(&replayed)
            .output()
            .expect("rustc starts");
        assert_eq!(
            compiled.status.code(),
            Some(0),
            "{name}: {replayed:?}\n{}",
            text(&compiled.stderr)
        );
        assert_eq!(text(&compiled.stderr), "", "{name}: {replayed:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_version_probe_is_known_by_its_arguments_alone() {
    for call in ["0|-vV", "1|-vV", "|-vV"] {
        assert!(is_version_probe(call), "{call}");
    }
    for call in ["0|-vV extra", "0|--edition 2024 -vV", "-vV"] {
        assert!(!is_version_probe(call), "{call}");
    }
}

#[cfg(unix)]
fn is_sysroot_probe(call: &str) -> bool {
    call.split_once('|')
        .is_some_and(|(_, arguments)| arguments == "--print sysroot")
}

#[cfg(unix)]
fn is_compile(call: &str) -> bool {
    !is_version_probe(call) && !is_sysroot_probe(call)
}

#[cfg(unix)]
fn build_with(scratch: &Scratch, rustc: &Path, cache: &Path, output: &str) -> Command {
    let mut command = command::pappaya();
    command
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, cache)
        .env(RUSTC_VARIABLE, rustc)
        .args(["build", "greet.papx", "-o", output, "--allow-other-rustc"]);
    command
}

#[cfg(unix)]
#[test]
fn build_runs_only_rustc_and_compiles_the_runtime_once_per_cache() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let recording = recording_rustc(scratch.dir());
    fs::write(&recording.gate, "").expect("the gate opens");
    let (rustc, log) = (&recording.rustc, &recording.log);
    let cache = scratch.dir().join("cache");
    for output in ["first", "second"] {
        let built = build_with(&scratch, rustc, &cache, output)
            .output()
            .expect("pappaya starts");
        assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    }
    let calls = fs::read_to_string(log).expect("the rustc calls");
    let calls: Vec<&str> = calls.lines().collect();
    assert_eq!(calls.len(), 9, "{calls:#?}");
    let sysroots = calls.iter().filter(|call| is_sysroot_probe(call)).count();
    assert_eq!(sysroots, 2, "{calls:#?}");
    assert!(
        calls.iter().all(|call| call.starts_with("0|")),
        "{calls:#?}"
    );
    assert_eq!(runtime_compiles(log), 1, "{calls:#?}");
    let compiles: Vec<&str> = calls
        .iter()
        .copied()
        .filter(|call| is_compile(call))
        .collect();
    assert_eq!(compiles.len(), 5, "{calls:#?}");
    let common = "--edition 2024 -C opt-level=3 -C debuginfo=0 -C codegen-units=1 --cap-lints warn --crate-type ";
    assert!(
        compiles
            .iter()
            .all(|call| call.starts_with(&format!("0|{common}"))),
        "{calls:#?}"
    );
    let programs = compiles
        .iter()
        .filter(|call| call.contains("--crate-name pappaya_program -A unconditional-recursion -A unreachable-code -A nonstandard-style -A unused-comparisons -o "))
        .count();
    let links = compiles
        .iter()
        .filter(|call| call.contains("--crate-type bin -C strip=symbols --extern pappaya_program="))
        .count();
    assert_eq!((programs, links), (2, 2), "{calls:#?}");
    let linker = format!(
        " -C linker={}",
        linker_on_path().expect("cc on PATH").display()
    );
    let bound = compiles
        .iter()
        .filter(|call| call.contains("--crate-type bin"))
        .all(|call| call.ends_with(&linker));
    assert!(bound, "{linker}: {calls:#?}");
}

#[cfg(unix)]
const STAGES: [(&str, &str); 3] = [
    ("runtime", "--crate-name pappaya_rt"),
    ("generated Rust", "--crate-name pappaya_program"),
    ("entry point", "--crate-type bin"),
];

#[cfg(unix)]
fn compiles(log: &Path) -> Vec<String> {
    fs::read_to_string(log)
        .expect("the rustc calls")
        .lines()
        .filter(|call| is_compile(call))
        .map(str::to_string)
        .collect()
}

#[cfg(unix)]
fn stages_of(compiles: &[String]) -> Vec<&'static str> {
    compiles
        .iter()
        .map(|call| {
            STAGES
                .iter()
                .find(|(_, marker)| call.contains(marker))
                .map_or("unknown", |(stage, _)| *stage)
        })
        .collect()
}

#[cfg(unix)]
fn greeting_of(binary: &Path) -> String {
    let ran = Command::new(binary)
        .arg("Ada")
        .output()
        .expect("the binary starts");
    assert_eq!(ran.status.code(), Some(0), "{}", text(&ran.stderr));
    text(&ran.stdout)
}

#[cfg(unix)]
#[test]
fn a_rustc_that_warns_on_every_compile_still_builds_and_says_nothing() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let tools = Scratch::new();
    let root = tools.dir().join("rustup-root");
    let recording = in_rustup_root(
        recording_rustc_finishing(
            tools.dir(),
            "case \"$*\" in -vV) exec \"$rustc\" \"$@\" ;; esac\n\"$rustc\" \"$@\"\nstatus=$?\necho 'warning: injected by the test' >&2\nexit $status",
        ),
        &root,
    );
    fs::write(&recording.gate, "").expect("the gate opens");
    let cache = scratch.dir().join("cache");
    let built = command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, &cache)
        .env("RUSTUP_HOME", &root)
        .args(["build", "greet.papx"])
        .output()
        .expect("pappaya starts");
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    assert_eq!(text(&built.stdout), "");
    assert_eq!(text(&built.stderr), "");
    assert_eq!(
        stages_of(&compiles(&recording.log)),
        STAGES.map(|(stage, _)| stage)
    );
    assert_eq!(greeting_of(&scratch.dir().join("greet")), "Hello, Ada.\n");
}

#[cfg(unix)]
#[test]
fn a_rustc_error_in_the_generated_rust_is_status_70_with_no_binary() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let recording = recording_rustc_finishing(
        scratch.dir(),
        &format!(
            "case \"$*\" in *'--crate-name pappaya_program'*) echo 'error: injected failure' >&2; exit 1 ;; esac\n{RUN_THE_REAL_RUSTC}"
        ),
    );
    fs::write(&recording.gate, "").expect("the gate opens");
    let cache = scratch.dir().join("cache");
    let built = build_with(&scratch, &recording.rustc, &cache, "greet")
        .output()
        .expect("pappaya starts");
    let said = text(&built.stderr);
    assert_eq!(built.status.code(), Some(70), "{said}");
    assert!(said.contains("error: injected failure"), "{said}");
    assert!(!scratch.dir().join("greet").exists());
}

#[cfg(unix)]
#[test]
fn every_compile_caps_lints_at_warn_and_none_denies_warnings() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let recording = recording_rustc(scratch.dir());
    fs::write(&recording.gate, "").expect("the gate opens");
    let cache = scratch.dir().join("cache");
    let built = build_with(&scratch, &recording.rustc, &cache, "greet")
        .output()
        .expect("pappaya starts");
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    assert_eq!(LINT_CAP, ["--cap-lints", "warn"]);
    let compiles = compiles(&recording.log);
    assert_eq!(stages_of(&compiles), STAGES.map(|(stage, _)| stage));
    for call in compiles {
        assert!(
            call.contains(&format!(" {} ", LINT_CAP.join(" "))),
            "{call}"
        );
        assert!(!call.contains("-D warnings"), "{call}");
    }
}

#[cfg(unix)]
#[test]
fn builds_started_together_on_an_empty_cache_keep_one_runtime() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let recording = recording_rustc(scratch.dir());
    let cache = scratch.dir().join("cache");
    let started: Vec<_> = ["one", "two", "three"]
        .iter()
        .map(|output| {
            build_with(&scratch, &recording.rustc, &cache, output)
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("pappaya starts")
        })
        .collect();
    open_gate_once_asked(&recording, 3).expect("every build asks rustc for its version");
    for build in started {
        let built = build.wait_with_output().expect("the build ends");
        assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    }
    one_runtime_and_its_lock(&cache);
    assert_eq!(runtime_compiles(&recording.log), 1);
    for output in ["one", "two", "three"] {
        let ran = Command::new(scratch.dir().join(output))
            .arg("Ada")
            .output()
            .expect("the binary starts");
        assert_eq!(text(&ran.stdout), "Hello, Ada.\n");
    }
}

#[cfg(unix)]
fn wait_for_runtime_compiles(log: &Path, compiles: usize) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(300);
    while runtime_compiles(log) < compiles {
        assert!(
            std::time::Instant::now() < deadline,
            "only {} of {compiles} runtime compilations started",
            runtime_compiles(log)
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[cfg(unix)]
#[test]
fn a_file_placed_in_a_damaged_runtime_while_it_compiles_again_is_kept() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let recording = recording_rustc(scratch.dir());
    fs::write(&recording.gate, "").expect("the gate opens");
    let cache = scratch.dir().join("cache");
    let first = build_with(&scratch, &recording.rustc, &cache, "first")
        .output()
        .expect("pappaya starts");
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stderr));
    fs::remove_file(&recording.gate).expect("the gate closes");
    let library = one_runtime_and_its_lock(&cache);
    fs::write(&library, "").expect("the library empties");
    let repair = build_with(&scratch, &recording.rustc, &cache, "second")
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("pappaya starts");
    wait_for_runtime_compiles(&recording.log, 2);
    let planted = library.with_file_name("notes.txt");
    fs::write(&planted, "notes").expect("a file of the user's");
    fs::write(&recording.gate, "").expect("the gate opens");
    let refused = repair.wait_with_output().expect("the build ends");
    let said = text(&refused.stderr);
    assert_eq!(refused.status.code(), Some(74), "{said}");
    assert!(said.contains("the cache did not make"), "{said}");
    assert_eq!(
        fs::read_to_string(&planted).expect("the file is kept"),
        "notes"
    );
    assert_eq!(fs::read(&library).expect("the library is kept"), b"");
    assert!(!scratch.dir().join("second").exists());
    assert_eq!(
        cache_entries(&cache).len(),
        2,
        "{:?}",
        cache_entries(&cache)
    );
}

#[cfg(unix)]
#[test]
fn builds_started_together_on_a_damaged_cache_repair_it_once() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let recording = recording_rustc(scratch.dir());
    fs::write(&recording.gate, "").expect("the gate opens");
    let cache = scratch.dir().join("cache");
    let first = build_with(&scratch, &recording.rustc, &cache, "first")
        .output()
        .expect("pappaya starts");
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stderr));
    fs::remove_file(&recording.gate).expect("the gate closes");
    let library = one_runtime_and_its_lock(&cache);
    fs::write(&library, "").expect("the library empties");
    let started: Vec<_> = ["one", "two", "three", "four"]
        .iter()
        .map(|output| {
            build_with(&scratch, &recording.rustc, &cache, output)
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("pappaya starts")
        })
        .collect();
    open_gate_once_asked(&recording, 5).expect("every build asks rustc for its version");
    for build in started {
        let built = build.wait_with_output().expect("the build ends");
        assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    }
    assert_eq!(one_runtime_and_its_lock(&cache), library);
    assert_eq!(runtime_compiles(&recording.log), 2);
    for output in ["one", "two", "three", "four"] {
        let ran = Command::new(scratch.dir().join(output))
            .arg("Ada")
            .output()
            .expect("the binary starts");
        assert_eq!(text(&ran.stdout), "Hello, Ada.\n");
    }
}

#[cfg(unix)]
fn marking_rustc(file: &Path, marker: &Path, release: &str) {
    marking_rustc_for(file, marker, release, &host());
}

#[cfg(unix)]
fn marking_rustc_for(file: &Path, marker: &Path, release: &str, host: &str) {
    executable::write(
        file,
        &format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\nprintf 'rustc {release} (a stub)\\nbinary: rustc\\nhost: {host}\\nrelease: {release}\\n'\n",
            marker.display()
        ),
    );
}

#[cfg(unix)]
fn compiling_rustc(folder: &Path, marker: &Path, release: &str) -> PathBuf {
    fs::create_dir_all(folder).expect("a folder for the rustc");
    let recording = recording_rustc_finishing(
        folder,
        &format!(
            "echo \"$*\" >> '{}'\ncase \"$*\" in -vV) printf 'rustc {release} (another)\\nbinary: rustc\\nhost: {}\\nrelease: {release}\\n'; exit 0 ;; esac\n{RUN_THE_REAL_RUSTC}",
            marker.display(),
            host()
        ),
    );
    fs::write(&recording.gate, "").expect("the gate opens");
    let rustc = folder.join("rustc");
    fs::rename(&recording.rustc, &rustc).expect("the stub is named rustc");
    rustc
}

#[cfg(unix)]
fn path_with_first(folders: &[&Path]) -> std::ffi::OsString {
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let listed = folders
        .iter()
        .map(|folder| folder.to_path_buf())
        .chain(std::env::split_paths(&inherited));
    std::env::join_paths(listed).expect("a PATH")
}

#[cfg(unix)]
struct Stubs {
    folder: PathBuf,
    markers: [PathBuf; 2],
}

#[cfg(unix)]
impl Stubs {
    fn new(scratch: &Scratch) -> Stubs {
        let folder = scratch.dir().join("stubs");
        let markers = [
            scratch.dir().join("stub-rustc-ran"),
            scratch.dir().join("stub-rustup-ran"),
        ];
        marking_rustc(&folder.join("rustc"), &markers[0], &pinned_release());
        executable::write(
            &folder.join("rustup"),
            &format!("#!/bin/sh\necho \"$*\" >> '{}'\n", markers[1].display()),
        );
        Stubs { folder, markers }
    }

    fn first<'c>(&self, command: &'c mut Command) -> &'c mut Command {
        let inherited = std::env::var_os("PATH").unwrap_or_default();
        let searched =
            std::iter::once(self.folder.clone()).chain(std::env::split_paths(&inherited));
        command
            .env("PATH", std::env::join_paths(searched).expect("a PATH"))
            .env(RUSTC_VARIABLE, self.folder.join("rustc"))
    }

    fn ran(&self) -> Vec<&PathBuf> {
        self.markers
            .iter()
            .filter(|marker| marker.exists())
            .collect()
    }
}

#[cfg(unix)]
#[test]
fn a_default_build_runs_only_the_pinned_rustc_under_the_rustup_root() {
    let scratch = Scratch::new();
    let program = scratch.dir().join("program");
    scratch.file("program/greet.papx", GREETING);
    let stubs = Stubs::new(&scratch);
    let home = scratch.dir().join("home");
    let root = home.join(".rustup");
    let recording = recording_rustup_root(scratch.dir(), &root);
    fs::write(&recording.gate, "").expect("the gate opens");
    for (output, rustup_home) in [("by-rustup-home", Some(&root)), ("by-home", None)] {
        let mut command = command::pappaya();
        command
            .current_dir(&program)
            .env(CACHE_VARIABLE, scratch.dir().join("cache"));
        stubs.first(&mut command);
        match rustup_home {
            Some(root) => command.env("RUSTUP_HOME", root),
            None => command.env_remove("RUSTUP_HOME").env("HOME", &home),
        };
        let built = command
            .args(["build", "greet.papx", "-o", output])
            .output()
            .expect("pappaya starts");
        assert_eq!(
            built.status.code(),
            Some(0),
            "{output}: {}",
            text(&built.stderr)
        );
        assert_eq!(text(&built.stderr), "", "{output}");
        assert_eq!(stubs.ran(), Vec::<&PathBuf>::new(), "{output}");
        assert_eq!(greeting_of(&program.join(output)), "Hello, Ada.\n");
    }
    let calls = fs::read_to_string(&recording.log).expect("the pinned rustc's calls");
    let probes = calls.lines().filter(|call| is_version_probe(call)).count();
    assert_eq!(probes, 2, "{calls}");
    let sysroots = calls.lines().filter(|call| is_sysroot_probe(call)).count();
    assert_eq!(sysroots, 2, "{calls}");
    assert_eq!(
        stages_of(&compiles(&recording.log)),
        [
            "runtime",
            "generated Rust",
            "entry point",
            "generated Rust",
            "entry point"
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_default_build_refuses_a_missing_linked_or_mismatched_pinned_rustc_with_69() {
    let scratch = Scratch::new();
    let program = scratch.dir().join("program");
    scratch.file("program/greet.papx", GREETING);
    let stubs = Stubs::new(&scratch);
    let empty = scratch.dir().join("empty-root");
    fs::create_dir(&empty).expect("an empty rustup root");
    let linked = scratch.dir().join("linked-root");
    let linked_bin = pinned_toolchain(&linked).join("bin");
    fs::create_dir_all(&linked_bin).expect("a toolchain folder");
    std::os::unix::fs::symlink(stubs.folder.join("rustc"), linked_bin.join("rustc"))
        .expect("a link to the stub");
    let mismatched = scratch.dir().join("mismatched-root");
    let mismatched_ran = scratch.dir().join("mismatched-rustc-ran");
    marking_rustc(
        &pinned_toolchain(&mismatched).join("bin/rustc"),
        &mismatched_ran,
        "0.0.1",
    );
    let pin = pinned_release();
    let wrong_host = scratch.dir().join("wrong-host-root");
    let wrong_host_ran = scratch.dir().join("wrong-host-rustc-ran");
    marking_rustc_for(
        &pinned_toolchain(&wrong_host).join("bin/rustc"),
        &wrong_host_ran,
        &pin,
        "x86_64-unknown-pappaya-elsewhere",
    );
    for root in [&empty, &linked, &mismatched, &wrong_host] {
        let mut command = command::pappaya();
        command
            .current_dir(&program)
            .env(CACHE_VARIABLE, cache())
            .env("RUSTUP_HOME", root);
        stubs.first(&mut command);
        let built = command
            .args(["build", "greet.papx"])
            .output()
            .expect("pappaya starts");
        let said = text(&built.stderr);
        let shown = format!("{}: {said}", root.display());
        assert_eq!(built.status.code(), Some(69), "{shown}");
        assert!(
            said.contains(&format!("`rustup toolchain install {pin}`")),
            "{shown}"
        );
        assert!(said.contains("--allow-other-rustc"), "{shown}");
        assert_eq!(stubs.ran(), Vec::<&PathBuf>::new(), "{shown}");
        assert!(!program.join("greet").exists(), "{shown}");
    }
    for ran in [&mismatched_ran, &wrong_host_ran] {
        assert_eq!(
            fs::read_to_string(ran).expect("the mismatched rustc was asked"),
            "-vV\n",
            "{}",
            ran.display()
        );
    }
}

#[cfg(unix)]
#[test]
fn a_rustup_root_inside_the_program_folder_or_its_checkout_is_refused_and_never_run() {
    let scratch = Scratch::new();
    let stubs = Stubs::new(&scratch);
    let inner_ran = scratch.dir().join("inner-rustc-ran");
    let pin = pinned_release();
    let app = scratch.dir().join("app");
    scratch.file("app/greet.papx", GREETING);
    let inside_app = app.join("rustup");
    marking_rustc(
        &pinned_toolchain(&inside_app).join("bin/rustc"),
        &inner_ran,
        &pin,
    );
    let checkout = scratch.dir().join("checkout");
    scratch.file("checkout/app/greet.papx", GREETING);
    fs::create_dir(checkout.join(".git")).expect("a git checkout");
    let inside_checkout = checkout.join("tools/rustup");
    marking_rustc(
        &pinned_toolchain(&inside_checkout).join("bin/rustc"),
        &inner_ran,
        &pin,
    );
    let outside_link = scratch.dir().join("outside-link");
    std::os::unix::fs::symlink(&inside_checkout, &outside_link)
        .expect("a link from outside into the checkout");
    let resolved = |folder: &Path| fs::canonicalize(folder).expect("a folder that exists");
    for (folder, rustup_home, root, holder) in [
        (
            app.clone(),
            inside_app.clone(),
            resolved(&inside_app),
            resolved(&app),
        ),
        (
            checkout.join("app"),
            outside_link.clone(),
            resolved(&inside_checkout),
            resolved(&checkout),
        ),
    ] {
        let mut command = command::pappaya();
        command
            .current_dir(&folder)
            .env(CACHE_VARIABLE, cache())
            .env("RUSTUP_HOME", &rustup_home);
        stubs.first(&mut command);
        let built = command
            .args(["build", "greet.papx"])
            .output()
            .expect("pappaya starts");
        let said = text(&built.stderr);
        let shown = format!("RUSTUP_HOME={}: {said}", rustup_home.display());
        assert_eq!(built.status.code(), Some(69), "{shown}");
        assert!(
            said.contains(&format!(
                "the rustup root {} is inside {}",
                root.display(),
                holder.display()
            )),
            "{shown}"
        );
        assert!(!inner_ran.exists(), "{shown}");
        assert_eq!(stubs.ran(), Vec::<&PathBuf>::new(), "{shown}");
        assert!(!folder.join("greet").exists(), "{shown}");
    }
}

#[cfg(unix)]
#[test]
fn allow_other_rustc_runs_rustc_or_else_the_path_rustc_and_names_it() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let named_ran = scratch.dir().join("named-rustc-ran");
    let named = compiling_rustc(&scratch.dir().join("named"), &named_ran, "0.0.1");
    let listed_ran = scratch.dir().join("listed-rustc-ran");
    let listed = compiling_rustc(&scratch.dir().join("listed"), &listed_ran, "0.0.2");
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let searched = std::env::join_paths(
        std::iter::once(scratch.dir().join("listed")).chain(std::env::split_paths(&inherited)),
    )
    .expect("a PATH");
    let resolved_scratch = fs::canonicalize(scratch.dir()).expect("the scratch folder");
    for (output, rustc, shown, release, ran, not_ran) in [
        (
            "absolute",
            Some(named.as_os_str()),
            named.clone(),
            "0.0.1",
            &named_ran,
            &listed_ran,
        ),
        (
            "relative",
            Some(std::ffi::OsStr::new("named/rustc")),
            resolved_scratch.join("named/rustc"),
            "0.0.1",
            &named_ran,
            &listed_ran,
        ),
        (
            "on-path",
            None,
            listed.clone(),
            "0.0.2",
            &listed_ran,
            &named_ran,
        ),
    ] {
        let mut command = command::pappaya();
        command
            .current_dir(scratch.dir())
            .env(CACHE_VARIABLE, scratch.dir().join("cache"))
            .env("PATH", &searched);
        match rustc {
            Some(rustc) => command.env(RUSTC_VARIABLE, rustc),
            None => command.env_remove(RUSTC_VARIABLE),
        };
        let built = command
            .args(["build", "greet.papx", "-o", output, "--allow-other-rustc"])
            .output()
            .expect("pappaya starts");
        let said = text(&built.stderr);
        assert_eq!(built.status.code(), Some(0), "{output}: {said}");
        assert_eq!(said.lines().count(), 1, "{output}: {said}");
        assert!(
            said.contains(&format!(
                "building with {}, release {release};",
                shown.display()
            )),
            "{output}: {said}"
        );
        assert!(
            fs::read_to_string(ran)
                .expect("the named rustc ran")
                .starts_with("-vV\n"),
            "{output}"
        );
        assert!(!not_ran.exists(), "{output}: {} ran", not_ran.display());
        fs::remove_file(ran).expect("the marker is read once");
        assert_eq!(greeting_of(&scratch.dir().join(output)), "Hello, Ada.\n");
    }
}

#[cfg(unix)]
#[test]
fn allow_other_rustc_never_looks_in_the_current_folder_and_refuses_an_empty_rustc() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let here_ran = scratch.dir().join("here-rustc-ran");
    compiling_rustc(scratch.dir(), &here_ran, "0.0.1");
    let listed_ran = scratch.dir().join("listed-rustc-ran");
    let listed = compiling_rustc(&scratch.dir().join("listed"), &listed_ran, "0.0.2");
    let listed_folder = listed.parent().expect("the listed folder").to_path_buf();
    let mut empty_entry_first = std::ffi::OsString::from(":");
    empty_entry_first.push(path_with_first(&[&listed_folder]));
    for (case, rustc, searched, wanted) in [
        ("PATH unset", None, None, Err("PATH is not set")),
        (
            "an empty PATH entry",
            None,
            Some(empty_entry_first.clone()),
            Ok(&listed_ran),
        ),
        (
            "RUSTC empty",
            Some(std::ffi::OsString::new()),
            Some(path_with_first(&[&listed_folder])),
            Err("RUSTC is set but empty"),
        ),
    ] {
        let mut command = command::pappaya();
        command
            .current_dir(scratch.dir())
            .env(CACHE_VARIABLE, scratch.dir().join("cache"));
        match &rustc {
            Some(rustc) => command.env(RUSTC_VARIABLE, rustc),
            None => command.env_remove(RUSTC_VARIABLE),
        };
        match &searched {
            Some(searched) => command.env("PATH", searched),
            None => command.env_remove("PATH"),
        };
        let built = command
            .args(["build", "greet.papx", "-o", "greet", "--allow-other-rustc"])
            .output()
            .expect("pappaya starts");
        let said = text(&built.stderr);
        assert!(!here_ran.exists(), "{case}: the current folder's rustc ran");
        match wanted {
            Err(reason) => {
                assert_eq!(built.status.code(), Some(69), "{case}: {said}");
                assert!(said.contains(reason), "{case}: {said}");
                assert!(!listed_ran.exists(), "{case}: {said}");
                assert!(!scratch.dir().join("greet").exists(), "{case}");
            }
            Ok(ran) => {
                assert_eq!(built.status.code(), Some(0), "{case}: {said}");
                assert!(ran.exists(), "{case}: {said}");
                fs::remove_file(ran).expect("the marker is read once");
                fs::remove_file(scratch.dir().join("greet")).expect("the binary is removed");
            }
        }
    }
}

#[cfg(unix)]
fn launchable_with_mode(folder: &Path, mode: u32) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let probe = folder.join("launch-probe");
    executable::write(&probe, "#!/bin/sh\nexit 0\n");
    fs::set_permissions(&probe, fs::Permissions::from_mode(mode)).expect("the probe's mode");
    Command::new(&probe).status().is_ok()
}

#[cfg(unix)]
#[test]
fn allow_other_rustc_skips_a_path_rustc_this_user_cannot_launch() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let broken = scratch.dir().join("broken");
    executable::write(&broken.join("rustc"), "#!/pappaya-no-such-interpreter\n");
    let locked_ran = scratch.dir().join("locked-rustc-ran");
    let locked = compiling_rustc(&scratch.dir().join("locked"), &locked_ran, "0.0.3");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o011)).expect("others may run it");
    let launchable = launchable_with_mode(&scratch.dir().join("probe"), 0o011);
    let good_ran = scratch.dir().join("good-rustc-ran");
    let good = compiling_rustc(&scratch.dir().join("good"), &good_ran, "0.0.2");
    let (wanted, release, unwanted) = if launchable {
        (&locked, "0.0.3", &good_ran)
    } else {
        (&good, "0.0.2", &locked_ran)
    };
    let built = command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, scratch.dir().join("cache"))
        .env_remove(RUSTC_VARIABLE)
        .env(
            "PATH",
            path_with_first(&[
                &broken,
                &scratch.dir().join("locked"),
                &scratch.dir().join("good"),
            ]),
        )
        .args(["build", "greet.papx", "--allow-other-rustc"])
        .output()
        .expect("pappaya starts");
    let said = text(&built.stderr);
    assert_eq!(built.status.code(), Some(0), "{said}");
    assert!(
        said.contains(&format!(
            "building with {}, release {release};",
            wanted.display()
        )),
        "{said}"
    );
    assert!(!unwanted.exists(), "{said}");
    assert_eq!(greeting_of(&scratch.dir().join("greet")), "Hello, Ada.\n");
}

#[cfg(unix)]
#[test]
fn allow_other_rustc_names_its_rustc_on_one_line_and_refuses_a_blank_release() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let odd_ran = scratch.dir().join("odd-rustc-ran");
    let odd = compiling_rustc(&scratch.dir().join("odd\nfolder"), &odd_ran, "0.0.1");
    let built = command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, scratch.dir().join("cache"))
        .env(RUSTC_VARIABLE, &odd)
        .args(["build", "greet.papx", "-o", "odd", "--allow-other-rustc"])
        .output()
        .expect("pappaya starts");
    let said = text(&built.stderr);
    assert_eq!(built.status.code(), Some(0), "{said}");
    assert_eq!(said.lines().count(), 1, "{said:?}");
    assert!(said.contains("odd\u{240a}folder"), "{said:?}");
    assert!(said.contains("release 0.0.1;"), "{said:?}");
    assert!(odd_ran.exists());
    let blank_ran = scratch.dir().join("blank-rustc-ran");
    let blank = scratch.dir().join("blank/rustc");
    compiling_rustc(&scratch.dir().join("blank"), &blank_ran, "");
    let built = command::pappaya()
        .current_dir(scratch.dir())
        .env(CACHE_VARIABLE, scratch.dir().join("cache"))
        .env(RUSTC_VARIABLE, &blank)
        .args([
            "build",
            "greet.papx",
            "-o",
            "blank-binary",
            "--allow-other-rustc",
        ])
        .output()
        .expect("pappaya starts");
    let said = text(&built.stderr);
    assert_eq!(built.status.code(), Some(69), "{said}");
    assert!(said.contains("did not report a rustc version"), "{said}");
    assert_eq!(
        fs::read_to_string(&blank_ran).expect("the blank rustc was asked"),
        "-vV\n"
    );
    assert!(!scratch.dir().join("blank-binary").exists());
}

#[cfg(unix)]
#[test]
fn the_default_rustup_root_builds_wherever_the_program_lies() {
    let scratch = Scratch::new();
    let stubs = Stubs::new(&scratch);
    let home = scratch.dir().join("home");
    let root = home.join(".rustup");
    let recording = recording_rustup_root(scratch.dir(), &root);
    fs::write(&recording.gate, "").expect("the gate opens");
    let alias = scratch.dir().join("home-alias");
    std::os::unix::fs::symlink(&home, &alias).expect("another name for the home folder");
    scratch.file("home/greet.papx", GREETING);
    scratch.file("home/projects/greet.papx", GREETING);
    for (case, folder, rustup_home, checkout) in [
        ("in the home folder", home.clone(), None, false),
        (
            "in the home folder, the root named through a link",
            home.clone(),
            Some(alias.join(".rustup")),
            false,
        ),
        (
            "under a home folder that is a git checkout",
            home.join("projects"),
            None,
            true,
        ),
    ] {
        if checkout {
            fs::create_dir_all(home.join(".git")).expect("the home folder is a checkout");
        }
        let mut command = command::pappaya();
        command
            .current_dir(&folder)
            .env(CACHE_VARIABLE, scratch.dir().join("cache"))
            .env("HOME", &home);
        stubs.first(&mut command);
        match &rustup_home {
            Some(named) => command.env("RUSTUP_HOME", named),
            None => command.env_remove("RUSTUP_HOME"),
        };
        let built = command
            .args(["build", "greet.papx", "-o", "greet"])
            .output()
            .expect("pappaya starts");
        let said = text(&built.stderr);
        assert_eq!(built.status.code(), Some(0), "{case}: {said}");
        assert_eq!(said, "", "{case}");
        assert_eq!(stubs.ran(), Vec::<&PathBuf>::new(), "{case}");
        assert_eq!(greeting_of(&folder.join("greet")), "Hello, Ada.\n");
        fs::remove_file(folder.join("greet")).expect("the binary is removed");
    }
}

#[cfg(target_os = "macos")]
fn through_the_data_volume(place: &Path) -> Option<PathBuf> {
    let [_, inside] = data_volume_spellings(&fs::canonicalize(place).expect("a place that exists"));
    Some(PathBuf::from(inside))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn through_the_data_volume(_place: &Path) -> Option<PathBuf> {
    None
}

#[cfg(unix)]
#[test]
fn a_rustup_root_named_another_way_or_behind_a_linked_program_is_still_refused() {
    let scratch = Scratch::new();
    let stubs = Stubs::new(&scratch);
    let inner_ran = scratch.dir().join("inner-rustc-ran");
    let pin = pinned_release();
    let app = scratch.dir().join("app");
    scratch.file("app/greet.papx", GREETING);
    let inside_app = app.join("rustup");
    marking_rustc(
        &pinned_toolchain(&inside_app).join("bin/rustc"),
        &inner_ran,
        &pin,
    );
    let alias = scratch.dir().join("app-alias");
    std::os::unix::fs::symlink(&app, &alias).expect("another name for the program's folder");
    let checkout = scratch.dir().join("checkout");
    scratch.file("checkout/app/greet.papx", GREETING);
    fs::create_dir(checkout.join(".git")).expect("a git checkout");
    let inside_checkout = checkout.join("tools/rustup");
    marking_rustc(
        &pinned_toolchain(&inside_checkout).join("bin/rustc"),
        &inner_ran,
        &pin,
    );
    let links = scratch.dir().join("links");
    fs::create_dir(&links).expect("a folder of links");
    std::os::unix::fs::symlink(checkout.join("app/greet.papx"), links.join("greet.papx"))
        .expect("a link to a program in the checkout");
    let resolved = |folder: &Path| fs::canonicalize(folder).expect("a folder that exists");
    let mut cases = vec![
        (
            "the root named through a link to the program's folder",
            app.clone(),
            alias.join("rustup"),
            resolved(&app),
        ),
        (
            "the program named through a link to its folder",
            alias.clone(),
            inside_app.clone(),
            resolved(&alias),
        ),
        (
            "a link at the program's own name",
            links.clone(),
            inside_checkout.clone(),
            resolved(&checkout),
        ),
    ];
    cases.extend(through_the_data_volume(&inside_app).map(|spelled| {
        (
            "the root spelled through the data volume",
            app.clone(),
            spelled,
            resolved(&app),
        )
    }));
    for (case, folder, rustup_home, holder) in cases {
        let mut command = command::pappaya();
        command
            .current_dir(&folder)
            .env(CACHE_VARIABLE, cache())
            .env("RUSTUP_HOME", &rustup_home);
        stubs.first(&mut command);
        let built = command
            .args(["build", "greet.papx"])
            .output()
            .expect("pappaya starts");
        let said = text(&built.stderr);
        let shown = format!("{case}: {said}");
        assert_eq!(built.status.code(), Some(69), "{shown}");
        assert!(
            said.contains(&format!(
                "the rustup root {} is inside {}",
                resolved(&rustup_home).display(),
                holder.display()
            )),
            "{shown}"
        );
        assert!(!inner_ran.exists(), "{shown}");
        assert_eq!(stubs.ran(), Vec::<&PathBuf>::new(), "{shown}");
        assert!(!folder.join("greet").exists(), "{shown}");
    }
}

#[cfg(unix)]
#[test]
fn a_pappaya_copied_out_of_the_checkout_builds_with_the_pin_it_carries() {
    let scratch = Scratch::new();
    let installed = scratch.dir().join("installed/pappaya");
    runnable::copy(Path::new(env!("CARGO_BIN_EXE_pappaya")), &installed)
        .expect("the pappaya binary is copied");
    let work = scratch.dir().join("work");
    scratch.file("work/greet.papx", GREETING);
    let checkout = fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .expect("the checkout");
    let resolved_work = fs::canonicalize(&work).expect("the work folder");
    assert!(
        !resolved_work.starts_with(&checkout),
        "{} is inside {}",
        resolved_work.display(),
        checkout.display()
    );
    assert!(
        resolved_work
            .ancestors()
            .all(|folder| !folder.join("rust-toolchain.toml").exists()),
        "{}",
        resolved_work.display()
    );
    let stubs = Stubs::new(&scratch);
    let mut command = command::colourless(Command::new(&installed));
    command.current_dir(&work).env(CACHE_VARIABLE, cache());
    stubs.first(&mut command);
    let built = command
        .args(["build", "greet.papx"])
        .output()
        .expect("the copied pappaya starts");
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    assert_eq!(text(&built.stderr), "");
    assert_eq!(stubs.ran(), Vec::<&PathBuf>::new());
    assert_eq!(greeting_of(&work.join("greet")), "Hello, Ada.\n");
}

#[cfg(unix)]
struct Root {
    _claimed: Workspace,
    folder: PathBuf,
}

#[cfg(unix)]
impl Root {
    fn claimed_in(parent: &Path, name: &str) -> Root {
        let claimed = Workspace::create_in(parent).expect("a fresh folder of its own");
        let folder = claimed.folder().join(name);
        fs::create_dir_all(folder.join("tmp")).expect("the root and its temporary folder");
        Root {
            _claimed: claimed,
            folder,
        }
    }
}

#[cfg(unix)]
struct Built {
    shown: String,
    binary: Vec<u8>,
    rust: Vec<u8>,
    map: Vec<u8>,
}

#[cfg(unix)]
fn copied_program(root: &Path, program: &str) {
    let chapter_one = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/chapter-one");
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/english-conformance");
    let files = if program == "sum.pap" {
        vec![(chapter_one.join("sum.pap"), root.join("sum.pap"))]
    } else {
        ["main.pap", "glossary.pap"]
            .map(|name| {
                (
                    suite.join(program).join(name),
                    root.join(program).join(name),
                )
            })
            .to_vec()
    };
    for (from, to) in files {
        fs::create_dir_all(to.parent().expect("a folder")).expect("the program's folder");
        fs::copy(from, to).expect("a program file");
    }
}

#[cfg(unix)]
fn built_in(root: &Path, program: &str, cache: &Path, warmth: &str) -> Built {
    let source = root.join(program);
    let shown = format!("{}, {warmth}", source.display());
    let output = format!("out-{warmth}");
    let rust = format!("rust-{warmth}");
    let built = command::pappaya()
        .current_dir(root)
        .env("TMPDIR", root.join("tmp"))
        .env(CACHE_VARIABLE, cache)
        .arg("build")
        .arg(&source)
        .args(["-o", &output, "--emit-rust", &rust])
        .output()
        .expect("pappaya starts");
    assert_eq!(
        built.status.code(),
        Some(0),
        "{shown}: {}",
        text(&built.stderr)
    );
    let read = |path: PathBuf| fs::read(&path).unwrap_or_else(|_| panic!("{}", path.display()));
    Built {
        binary: read(root.join(&output)),
        rust: read(root.join(&rust).join(PROGRAM_FILE)),
        map: read(root.join(&rust).join(MAP_FILE)),
        shown,
    }
}

#[cfg(unix)]
fn holds(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|window| window == needle)
}

#[cfg(unix)]
fn runtime_inputs(cache: &Path) -> (Vec<String>, Vec<u8>) {
    let entries = cache_entries(cache);
    let library = one_runtime_and_its_lock(cache);
    let inputs = fs::read(library.with_file_name(INPUTS_FILE)).expect("the runtime's inputs");
    (entries, inputs)
}

#[cfg(unix)]
#[test]
fn the_same_english_builds_the_same_bytes_from_two_folders_cold_and_warm() {
    let short = Root::claimed_in(&std::env::temp_dir(), "r");
    let long = Root::claimed_in(
        Path::new(env!("CARGO_TARGET_TMPDIR")),
        "a-second-root-of-another-length",
    );
    assert_ne!(
        short.folder.as_os_str().len(),
        long.folder.as_os_str().len()
    );
    for program in ["sum.pap", "e1-glossary-file"] {
        let mut builds: Vec<Built> = Vec::new();
        let mut manifests = Vec::new();
        for root in [&short.folder, &long.folder] {
            copied_program(root, program);
            let cache = root.join(format!("cache-{program}"));
            for warmth in ["cold", "warm"] {
                builds.push(built_in(root, program, &cache, warmth));
            }
            manifests.push(runtime_inputs(&cache));
        }
        assert_eq!(manifests[0], manifests[1], "{program}: the runtime keys");
        let first = &builds[0];
        for other in &builds[1..] {
            let pair = format!("{} and {}", first.shown, other.shown);
            assert_eq!(first.rust, other.rust, "{pair}: the emitted Rust");
            assert_eq!(first.map, other.map, "{pair}: the map");
            assert!(first.binary == other.binary, "{pair}: the binaries differ");
        }
        for build in &builds {
            for root in [&short.folder, &long.folder] {
                let canonical = fs::canonicalize(root).expect("the root");
                for folder in [root.clone(), canonical] {
                    for path in [
                        folder.clone(),
                        folder.join("tmp"),
                        folder.join(format!("cache-{program}")),
                    ] {
                        let needle = path.as_os_str().as_encoded_bytes();
                        assert!(
                            !holds(&build.binary, needle),
                            "{}: the binary holds {}",
                            build.shown,
                            path.display()
                        );
                    }
                }
            }
            for prefix in ["pappaya-build-", "staging-", "pappaya-conformance-"] {
                assert!(
                    !holds(&build.binary, prefix.as_bytes()),
                    "{}: the binary holds {prefix}",
                    build.shown
                );
            }
        }
    }
}

#[cfg(unix)]
fn version_said_by(rustc: &Path) -> String {
    let said = Command::new(rustc).arg("-vV").output().expect("rustc runs");
    assert!(said.status.success());
    String::from_utf8(said.stdout).expect("UTF-8")
}

#[cfg(unix)]
fn version_stub(stub: &Path, version: &Path, real: &Path, round: &str) {
    executable::write(
        stub,
        &format!(
            "#!/bin/sh\nround={round}\nif [ \"$#\" = 1 ] && [ \"$1\" = -vV ]; then exec cat '{}'; fi\nexec '{}' \"$@\"\n",
            version.display(),
            real.display()
        ),
    );
}

#[cfg(unix)]
fn differing_fields(one: &[u8], other: &[u8]) -> Vec<String> {
    let (one, other) = (text(one), text(other));
    one.lines()
        .zip(other.lines())
        .filter(|(a, b)| a != b)
        .map(|(a, _)| a.split_once('=').map_or(a, |(name, _)| name).to_string())
        .collect()
}

#[cfg(unix)]
fn runtimes(cache: &Path) -> Vec<String> {
    cache_entries(cache)
        .into_iter()
        .filter(|name| !name.ends_with(".lock"))
        .collect()
}

#[cfg(unix)]
fn one_more_runtime(cache: &Path, before: &[String]) -> String {
    let now = runtimes(cache);
    let added: Vec<&String> = now.iter().filter(|name| !before.contains(name)).collect();
    assert_eq!((now.len(), added.len()), (before.len() + 1, 1), "{now:?}");
    added[0].clone()
}

#[cfg(unix)]
fn manifest_of(cache: &Path, entry: &str) -> Vec<u8> {
    fs::read(cache.join(entry).join(INPUTS_FILE)).expect("the entry's inputs")
}

#[cfg(unix)]
#[test]
fn only_runtime_inputs_add_a_runtime_entry_and_two_processes_compute_one_key() {
    let scratch = Scratch::new();
    let program = scratch.file(
        "sum.pap",
        &fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/chapter-one/sum.pap"),
        )
        .expect("sum.pap"),
    );
    let cache = scratch.dir().join("cache");
    let build = |rustc: Option<&Path>, output: &str| {
        let mut command = command::pappaya();
        command
            .current_dir(scratch.dir())
            .env(CACHE_VARIABLE, &cache)
            .args(["build", "sum.pap", "-o", output]);
        if let Some(rustc) = rustc {
            command
                .env(RUSTC_VARIABLE, rustc)
                .arg(pappaya_rust::build::ALLOW_OTHER_RUSTC);
        }
        let built = command.output().expect("pappaya starts");
        assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
        fs::read(scratch.dir().join(output)).expect("the binary")
    };
    let first = build(None, "first");
    let toolchain = Toolchain::find(Rustc::Pinned, &program).expect("the pinned rustc");
    let (entries, inputs) = runtime_inputs(&cache);
    assert_eq!(
        entries[0],
        format!("{RUNTIME_ENTRY}{}", toolchain.inputs().key())
    );
    assert_eq!(text(&inputs), toolchain.inputs().render());
    let written = fs::read_to_string(&program).expect("the program");
    fs::write(&program, written.replace("1 to 10", "1 to 11")).expect("the program changed");
    let changed = build(None, "changed");
    assert!(first != changed, "a changed program built the same binary");
    assert_eq!(runtime_inputs(&cache).0, entries);
    let real = toolchain.rustc_path();
    let stub = scratch.dir().join("tools/rustc");
    let version = scratch.dir().join("tools/version.txt");
    let real_version = version_said_by(real);
    let mut seen = runtimes(&cache);
    for (round, said) in [
        ("one", real_version.clone()),
        ("two", real_version.clone()),
        (
            "three",
            format!("{real_version}pappaya-test: another rustc\n"),
        ),
    ] {
        version_stub(&stub, &version, real, round);
        fs::write(&version, &said).expect("the stub's -vV");
        assert_eq!(version_said_by(&stub), said, "{round}");
        build(Some(&stub), round);
        let added = one_more_runtime(&cache, &seen);
        assert_eq!(
            differing_fields(
                &manifest_of(&cache, seen.last().expect("an earlier entry")),
                &manifest_of(&cache, &added)
            ),
            ["rustc"],
            "{round}"
        );
        seen.push(added);
    }
}

#[cfg(unix)]
fn forwarding_cc(stub: &Path, log: &Path, real: &Path, round: &str) {
    executable::write(
        stub,
        &format!(
            "#!/bin/sh\nprintf '%s|%s\\n' '{round}' \"$*\" >> '{}'\nexec '{}' \"$@\"\n",
            log.display(),
            real.display()
        ),
    );
}

#[cfg(unix)]
#[test]
fn the_cc_the_runtime_key_measures_is_the_cc_that_links() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    executable::write(&scratch.dir().join("cc"), "#!/bin/sh\nexit 1\n");
    let real = linker_on_path().expect("cc on PATH");
    let tools = scratch.dir().join("tools");
    let stub = tools.join("cc");
    let log = scratch.dir().join("cc-calls.txt");
    let searched = format!(
        ":{}:{}",
        tools.display(),
        std::env::var("PATH").expect("PATH")
    );
    let cache = scratch.dir().join("cache");
    let build = |output: &str| {
        let built = command::pappaya()
            .current_dir(scratch.dir())
            .env("PATH", &searched)
            .env(CACHE_VARIABLE, &cache)
            .args(["build", "greet.papx", "-o", output])
            .output()
            .expect("pappaya starts");
        assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    };
    forwarding_cc(&stub, &log, &real, "one");
    build("first");
    let first = runtimes(&cache);
    assert_eq!(first.len(), 1, "{first:?}");
    let canonical = fs::canonicalize(&stub).expect("the stub");
    let measured = format!(
        "linker={} {} ",
        escaped(canonical.as_os_str().as_encoded_bytes()),
        file_digest(&canonical).expect("the stub's digest")
    );
    let manifest = text(&manifest_of(&cache, &first[0]));
    assert!(
        manifest.lines().any(|line| line.starts_with(&measured)),
        "{measured}: {manifest}"
    );
    forwarding_cc(&stub, &log, &real, "two");
    build("second");
    let second = one_more_runtime(&cache, &first);
    assert_eq!(
        differing_fields(
            &manifest_of(&cache, &first[0]),
            &manifest_of(&cache, &second)
        ),
        ["linker"]
    );
    let calls = fs::read_to_string(&log).expect("the stub's calls");
    let links: Vec<&str> = calls
        .lines()
        .filter_map(|call| call.split_once('|'))
        .filter(|(_, arguments)| *arguments != "--version")
        .map(|(round, _)| round)
        .collect();
    assert_eq!(links, ["one", "two"], "{calls}");
}

#[cfg(target_os = "macos")]
fn an_sdk_root(_: &Path) -> PathBuf {
    let said = Command::new("xcrun")
        .arg("--show-sdk-path")
        .output()
        .expect("xcrun runs");
    assert!(said.status.success());
    PathBuf::from(text(&said.stdout).trim())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn an_sdk_root(scratch: &Path) -> PathBuf {
    scratch.join("sdk")
}

#[cfg(unix)]
#[test]
fn the_env_field_holds_the_values_passed_and_never_a_deployment_target() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    let cache = scratch.dir().join("cache");
    let build = |output: &str, set: Option<(&str, &OsStr)>| {
        let mut command = command::pappaya();
        command
            .current_dir(scratch.dir())
            .env_remove("SDKROOT")
            .env_remove("MACOSX_DEPLOYMENT_TARGET")
            .env(CACHE_VARIABLE, &cache)
            .args(["build", "greet.papx", "-o", output]);
        if let Some((name, value)) = set {
            command.env(name, value);
        }
        let built = command.output().expect("pappaya starts");
        assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    };
    let env_line = |entry: &str| -> String {
        text(&manifest_of(&cache, entry))
            .lines()
            .find(|line| line.starts_with("env="))
            .expect("an env line")
            .to_string()
    };
    build("plain", None);
    let plain = runtimes(&cache);
    assert_eq!(plain.len(), 1, "{plain:?}");
    build(
        "deployment",
        Some(("MACOSX_DEPLOYMENT_TARGET", OsStr::new("15.0"))),
    );
    assert_eq!(runtimes(&cache), plain);
    assert!(
        env_line(&plain[0]).ends_with(" MACOSX_DEPLOYMENT_TARGET="),
        "{}",
        env_line(&plain[0])
    );
    let sdk = an_sdk_root(scratch.dir());
    build("sdkroot", Some(("SDKROOT", sdk.as_os_str())));
    let added = one_more_runtime(&cache, &plain);
    assert_eq!(
        differing_fields(
            &manifest_of(&cache, &plain[0]),
            &manifest_of(&cache, &added)
        ),
        ["env"]
    );
    let passed = format!("SDKROOT={} ", escaped(sdk.as_os_str().as_encoded_bytes()));
    assert!(env_line(&added).contains(&passed), "{}", env_line(&added));
}

#[cfg(unix)]
#[test]
fn a_probe_that_fails_is_reported_on_one_line_with_no_control_character() {
    let scratch = Scratch::new();
    scratch.file("greet.papx", GREETING);
    scratch.file("say.pap", "Say \"hi\".\n");
    let rustc = scratch.dir().join("tools/rustc");
    executable::write(
        &rustc,
        &format!(
            "#!/bin/sh\nif [ \"$1\" = --print ]; then printf 'no\\033[31m sysroot\\nhere\\n' >&2; exit 1; fi\nexec '{}' \"$@\"\n",
            real_rustc().display()
        ),
    );
    for program in ["greet.papx", "say.pap"] {
        let built = command::pappaya()
            .current_dir(scratch.dir())
            .env(CACHE_VARIABLE, scratch.dir().join("cache"))
            .env(RUSTC_VARIABLE, &rustc)
            .args(["build", program, "-o", "never", "--allow-other-rustc"])
            .output()
            .expect("pappaya starts");
        let said = text(&built.stderr);
        assert_eq!(built.status.code(), Some(74), "{program}: {said}");
        assert_eq!(said.lines().count(), 1, "{program}: {said}");
        assert!(said.contains("--print sysroot"), "{program}: {said}");
        assert!(!built.stderr.contains(&0x1b), "{program}: {said}");
        assert!(!scratch.dir().join("never").exists());
    }
}

fn place_in(place: &str) -> Option<(&str, u32, u32)> {
    let mut parts = place.rsplitn(3, ':');
    let col = parts.next()?.parse().ok()?;
    let line = parts.next()?.parse().ok()?;
    Some((parts.next()?, line, col))
}

fn strict_heading(heading: &str) -> Option<((&str, u32, u32), &str)> {
    let (place, rest) = heading.split_once(": ")?;
    Some((place_in(place)?, rest.split_once(' ')?.0))
}

fn english_heading(heading: &str) -> Option<(&str, &str, (&str, u32, u32))> {
    let (code, rest) = heading.split_once(" (")?;
    let (rule, rest) = rest.split_once(") at ")?;
    let (placed, _) = rest.split_once("): ")?;
    let (_, place) = placed.rsplit_once(" (")?;
    Some((code, rule, place_in(place)?))
}

fn first_line(output: &Output) -> String {
    text(&output.stderr)
        .lines()
        .next()
        .unwrap_or_default()
        .to_string()
}

#[test]
fn a_nested_program_s_abort_names_its_own_file_in_run_and_in_its_binary() {
    let scratch = Scratch::new();
    scratch.file(
        "deep/er/abort.papx",
        "function main() -> Int {\n    let z = 0;\n    return 1 / z;\n}\n",
    );
    scratch.file(
        "deep/er/main.pap",
        "Say \"before\".\nLet the xs be a list of 4.\nSay the item at position 1 in the xs.\n",
    );
    let mut headings = Vec::new();
    for (program, binary) in [
        ("deep/er/abort.papx", "strict-abort"),
        ("deep/er/main.pap", "english-abort"),
    ] {
        let ran = pappaya(scratch.dir(), &["run", program]);
        let built = pappaya(scratch.dir(), &["build", program, "-o", binary]);
        assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
        let native = said_by(&scratch.dir().join(binary));
        assert_eq!(ran.status.code(), Some(2), "{}", text(&ran.stderr));
        assert_eq!(native.status.code(), ran.status.code());
        assert_eq!(native.stdout, ran.stdout);
        assert_eq!(native.stderr, ran.stderr);
        headings.push(first_line(&ran));
    }
    assert_eq!(
        strict_heading(&headings[0]),
        Some((("abort.papx", 3, 12), "R0003")),
        "{}",
        headings[0]
    );
    assert_eq!(
        english_heading(&headings[1]),
        Some(("R0002", "R15", ("main.pap", 3, 1))),
        "{}",
        headings[1]
    );
}

#[test]
fn a_nested_program_s_refusal_names_the_file_as_supplied() {
    let scratch = Scratch::new();
    scratch.file(
        "deep/er/bad.papx",
        "function main() -> Int { return \"a\"; }\n",
    );
    scratch.file("deep/er/bad.pap", "Frobnicate the width.\n");
    let mut headings = Vec::new();
    for program in ["deep/er/bad.papx", "deep/er/bad.pap"] {
        let ran = pappaya(scratch.dir(), &["run", program]);
        let built = pappaya(scratch.dir(), &["build", program, "-o", "never"]);
        assert_eq!(ran.status.code(), Some(3), "{}", text(&ran.stderr));
        assert_eq!(built.status.code(), Some(3), "{}", text(&built.stderr));
        assert_eq!(built.stderr, ran.stderr);
        assert!(!scratch.dir().join("never").exists());
        headings.push(first_line(&ran));
    }
    let strict = strict_heading(&headings[0]);
    assert!(
        strict.is_some_and(|((file, line, _), code)| file == "deep/er/bad.papx"
            && line == 1
            && code.starts_with('E')),
        "{}",
        headings[0]
    );
    let english = english_heading(&headings[1]);
    assert!(
        english.is_some_and(
            |(code, _, place)| code.starts_with('G') && place == ("deep/er/bad.pap", 1, 1)
        ),
        "{}",
        headings[1]
    );
}
