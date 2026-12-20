use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(unix)]
use std::time::{Duration, Instant};

use pappaya_rust::build::RUNTIME_ENTRY;

pub fn cache_entries(cache: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(cache)
        .expect("the cache")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

pub fn one_runtime_and_its_lock(cache: &Path) -> PathBuf {
    let names = cache_entries(cache);
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names[0].starts_with(RUNTIME_ENTRY), "{names:?}");
    assert_eq!(names[1], format!("{}.lock", names[0]), "{names:?}");
    cache.join(&names[0]).join("libpappaya_rt.rlib")
}

pub fn real_rustc() -> PathBuf {
    let sysroot = Command::new("rustc")
        .args(["--print", "sysroot"])
        .output()
        .expect("rustc runs");
    PathBuf::from(String::from_utf8_lossy(&sysroot.stdout).trim()).join("bin/rustc")
}

pub fn pinned_release() -> String {
    let toolchain = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rust-toolchain.toml");
    let text = fs::read_to_string(&toolchain).expect("rust-toolchain.toml");
    text.lines()
        .find_map(|line| line.strip_prefix("channel = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .expect("rust-toolchain.toml pins a channel")
        .to_string()
}

pub fn host() -> String {
    let said = Command::new(real_rustc())
        .arg("-vV")
        .output()
        .expect("rustc runs");
    String::from_utf8_lossy(&said.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .expect("rustc names its host")
        .to_string()
}

pub fn pinned_toolchain(root: &Path) -> PathBuf {
    root.join("toolchains")
        .join(format!("{}-{}", pinned_release(), host()))
}

#[cfg(unix)]
pub struct Recording {
    pub rustc: PathBuf,
    pub log: PathBuf,
    pub gate: PathBuf,
}

#[cfg(unix)]
pub const RUN_THE_REAL_RUSTC: &str = "exec \"$rustc\" \"$@\"";

#[cfg(unix)]
pub fn recording_rustc(folder: &Path) -> Recording {
    recording_rustc_finishing(folder, RUN_THE_REAL_RUSTC)
}

#[cfg(unix)]
pub fn recording_rustc_finishing(folder: &Path, finish: &str) -> Recording {
    let log = folder.join("rustc-calls");
    let gate = folder.join("runtime-may-compile");
    let rustc = real_rustc();
    let script = folder.join("recording-rustc");
    crate::executable::write(
        &script,
        &format!(
            "#!/bin/sh\nprintf '%s|%s\\n' \"$RUSTUP_AUTO_INSTALL\" \"$*\" >> '{}'\ncase \"$*\" in *'--crate-name pappaya_rt'*) while [ ! -e '{}' ]; do sleep 0.01; done ;; esac\nrustc='{}'\nDYLD_FALLBACK_LIBRARY_PATH='{}'\nexport DYLD_FALLBACK_LIBRARY_PATH\n{finish}\n",
            log.display(),
            gate.display(),
            rustc.display(),
            rustc
                .parent()
                .and_then(Path::parent)
                .expect("a sysroot")
                .join("lib")
                .display()
        ),
    );
    Recording {
        rustc: script,
        log,
        gate,
    }
}

#[cfg(unix)]
pub fn recording_rustup_root(folder: &Path, root: &Path) -> Recording {
    in_rustup_root(recording_rustc(folder), root)
}

#[cfg(unix)]
pub fn in_rustup_root(recording: Recording, root: &Path) -> Recording {
    let rustc = pinned_toolchain(root).join("bin/rustc");
    fs::create_dir_all(rustc.parent().expect("the toolchain's bin folder"))
        .expect("the toolchain folder");
    fs::rename(&recording.rustc, &rustc).expect("the recording rustc in the toolchain folder");
    Recording { rustc, ..recording }
}

#[cfg(unix)]
pub fn is_version_probe(call: &str) -> bool {
    call.split_once('|')
        .is_some_and(|(_, arguments)| arguments == "-vV")
}

#[cfg(unix)]
fn version_calls(log: &Path) -> usize {
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .filter(|call| is_version_probe(call))
        .count()
}

#[cfg(unix)]
pub fn open_gate_once_asked(recording: &Recording, versions: usize) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(300);
    let mut asked = version_calls(&recording.log);
    while asked < versions && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
        asked = version_calls(&recording.log);
    }
    fs::write(&recording.gate, "").expect("the gate opens");
    if asked < versions {
        return Err(format!(
            "only {asked} of {versions} builds asked rustc for its version before the runtime compile was let go"
        ));
    }
    Ok(())
}

#[cfg(unix)]
pub fn runtime_compiles(log: &Path) -> usize {
    fs::read_to_string(log)
        .expect("the rustc calls")
        .lines()
        .filter(|call| call.contains("--crate-name pappaya_rt"))
        .count()
}
