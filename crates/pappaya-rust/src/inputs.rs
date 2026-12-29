use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::build::BuildError;

pub const MANIFEST_VERSION: &str = "1";
pub const INPUTS_FILE: &str = "inputs";
pub const KEY_DIGITS: usize = 64;
pub const REMAP: &str = "--remap-path-prefix";
pub const WORKSPACE_TARGET: &str = "/pappaya/workspace";
pub const CACHE_TARGET: &str = "/pappaya/cache";
pub const PASSED_VARIABLES: [&str; 3] = ["SDKROOT", "DEVELOPER_DIR", "MACOSX_DEPLOYMENT_TARGET"];
pub const FIELDS: [&str; 8] = [
    "manifest", "rustc", "linker", "sdk", "target", "codegen", "runtime", "env",
];
const DRIVER: &str = "librustc_driver";
const SYSTEM_LIBRARY: &str = "usr/lib/libSystem.tbd";
const CHUNK: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inputs {
    values: [String; FIELDS.len()],
}

#[derive(Debug, Clone, Copy)]
pub struct Codegen<'a> {
    pub edition: &'a str,
    pub flags: &'a [&'a str],
    pub lints: &'a [&'a str],
    pub binary: &'a [&'a str],
}

#[derive(Debug, Clone, Copy)]
pub struct Sdk<'a> {
    pub path: &'a Path,
    pub version: &'a [u8],
}

#[derive(Debug, Clone, Copy)]
pub struct Linker<'a> {
    pub cc: &'a Path,
    pub version: &'a [u8],
    pub ld: Option<&'a Path>,
}

#[derive(Debug, Clone, Copy)]
pub struct Found<'a> {
    pub rustc: &'a Path,
    pub version: &'a [u8],
    pub sysroot: &'a Path,
    pub host: &'a str,
    pub linker: Linker<'a>,
    pub sdk: Option<Sdk<'a>>,
    pub codegen: Codegen<'a>,
    pub runtime: &'a [(&'a str, &'a str)],
    pub passed: &'a [(&'a str, OsString)],
}

fn room_for_three_readers(input: &Path) -> bool {
    let Ok(first) = fs::File::open(input) else {
        return false;
    };
    let Ok(_second) = first.try_clone() else {
        return false;
    };
    first.try_clone().is_ok()
}

impl Inputs {
    pub fn read(found: &Found<'_>) -> Result<Inputs, BuildError> {
        std::thread::scope(|scope| {
            let target = if room_for_three_readers(found.rustc) {
                std::thread::Builder::new()
                    .spawn_scoped(scope, || read_target(found.host, found.sysroot, true))
                    .ok()
            } else {
                None
            };
            let rustc = rustc_identity(found.rustc, found.version, found.sysroot)?;
            let linker = linker_identity(&found.linker)?;
            let sdk = sdk_identity(found.sdk)?;
            let target = match target {
                Some(worker) => worker.join().expect("the target reader completes"),
                None => target_identity(found.host, found.sysroot),
            }?;
            Ok(Inputs {
                values: [
                    MANIFEST_VERSION.to_string(),
                    rustc,
                    linker,
                    sdk,
                    target,
                    codegen(&found.codegen),
                    runtime_identity(found.runtime),
                    passed(found.passed),
                ],
            })
        })
    }

    pub fn render(&self) -> String {
        FIELDS
            .iter()
            .zip(&self.values)
            .map(|(name, value)| format!("{name}={value}\n"))
            .collect()
    }

    pub fn key(&self) -> String {
        hex(&Sha256::digest(self.render().as_bytes()))
    }

    pub fn field(&self, name: &str) -> Option<&str> {
        FIELDS
            .iter()
            .position(|field| *field == name)
            .map(|index| self.values[index].as_str())
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn digest_of(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn unreadable(path: &Path, error: &std::io::Error) -> BuildError {
    BuildError::files_at(
        format!(
            "cannot read {}, an input of the build: {error}; the runtime's key needs its SHA-256, so nothing is built",
            path.display()
        ),
        path,
    )
}

pub fn file_digest(path: &Path) -> Result<String, BuildError> {
    file_digest_with(path, &mut Vec::new())
}

fn file_digest_with(path: &Path, chunk: &mut Vec<u8>) -> Result<String, BuildError> {
    let mut file = fs::File::open(path).map_err(|error| unreadable(path, &error))?;
    let mut hasher = Sha256::new();
    chunk.resize(CHUNK, 0);
    loop {
        let read = file.read(chunk).map_err(|error| unreadable(path, &error))?;
        if read == 0 {
            return Ok(hex(&hasher.finalize()));
        }
        hasher.update(&chunk[..read]);
    }
}

pub fn escaped(raw: &[u8]) -> String {
    let mut text = String::new();
    for chunk in raw.utf8_chunks() {
        for c in chunk.valid().chars() {
            match c {
                '\\' => text.push_str("\\\\"),
                '\n' => text.push_str("\\n"),
                '\r' => text.push_str("\\r"),
                ' ' => text.push_str("\\s"),
                c => text.push(c),
            }
        }
        for byte in chunk.invalid() {
            text.push_str(&format!("\\x{byte:02x}"));
        }
    }
    text
}

fn shown_path(path: &Path) -> String {
    escaped(path.as_os_str().as_encoded_bytes())
}

fn canonical(path: &Path) -> Result<PathBuf, BuildError> {
    fs::canonicalize(path).map_err(|error| unreadable(path, &error))
}

fn identity(path: &Path) -> Result<String, BuildError> {
    let canonical = canonical(path)?;
    Ok(format!(
        "{} {}",
        shown_path(&canonical),
        file_digest(&canonical)?
    ))
}

fn listed(
    folder: &Path,
    chosen: impl Fn(&OsStr) -> bool,
) -> Result<Vec<(PathBuf, u64)>, BuildError> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).map_err(|error| unreadable(folder, &error))? {
        let file = entry.map_err(|error| unreadable(folder, &error))?.path();
        if !file.file_name().is_some_and(&chosen) {
            continue;
        }
        let metadata = fs::metadata(&file).map_err(|error| unreadable(&file, &error))?;
        if metadata.is_file() {
            files.push((file, metadata.len()));
        }
    }
    files.sort();
    Ok(files)
}

fn named_digests(files: &[(PathBuf, u64)]) -> Result<String, BuildError> {
    let mut chunk = Vec::new();
    let digests = files
        .iter()
        .map(|(file, _)| {
            let name = file.file_name().unwrap_or(file.as_os_str());
            Ok(format!(
                "{} {}",
                escaped(name.as_encoded_bytes()),
                file_digest_with(file, &mut chunk)?
            ))
        })
        .collect::<Result<Vec<_>, BuildError>>()?;
    Ok(digests.join(" "))
}

pub fn compiler_in(sysroot: &Path) -> PathBuf {
    sysroot
        .join("bin")
        .join(format!("rustc{}", std::env::consts::EXE_SUFFIX))
}

pub fn rustc_identity(rustc: &Path, version: &[u8], sysroot: &Path) -> Result<String, BuildError> {
    let mut parts = vec![identity(rustc)?, digest_of(version)];
    let compiler = compiler_in(sysroot);
    if canonical(&compiler)? != canonical(rustc)? {
        parts.push(identity(&compiler)?);
    }
    let drivers = listed(&sysroot.join("lib"), |name| {
        name.as_encoded_bytes().starts_with(DRIVER.as_bytes())
    })?;
    parts.push(named_digests(&drivers)?);
    Ok(parts.join(" "))
}

pub fn linker_identity(linker: &Linker<'_>) -> Result<String, BuildError> {
    let mut parts = vec![identity(linker.cc)?, escaped(linker.version)];
    if let Some(ld) = linker.ld {
        parts.push(identity(ld)?);
    }
    Ok(parts.join(" "))
}

pub fn sdk_identity(sdk: Option<Sdk<'_>>) -> Result<String, BuildError> {
    let Some(sdk) = sdk else {
        return Ok(String::new());
    };
    Ok(format!(
        "{} {} {}",
        shown_path(sdk.path),
        escaped(sdk.version),
        file_digest(&sdk.path.join(SYSTEM_LIBRARY))?
    ))
}

fn target_digests(files: &[(PathBuf, u64)]) -> Result<String, BuildError> {
    if files.len() < 2 {
        return named_digests(files);
    }
    let total: u128 = files.iter().map(|(_, size)| u128::from(*size)).sum();
    let mut left_bytes = 0;
    let mut split = 1;
    let mut smallest_gap = u128::MAX;
    for (index, (_, size)) in files.iter().enumerate().take(files.len() - 1) {
        left_bytes += u128::from(*size);
        let gap = left_bytes.abs_diff(total - left_bytes);
        if gap < smallest_gap {
            smallest_gap = gap;
            split = index + 1;
        }
    }
    let (first, last) = files.split_at(split);
    std::thread::scope(|scope| {
        let Ok(worker) = std::thread::Builder::new().spawn_scoped(scope, || named_digests(last))
        else {
            return named_digests(files);
        };
        let first = named_digests(first)?;
        let last = worker.join().expect("the second target reader completes")?;
        Ok(format!("{first} {last}"))
    })
}

pub fn target_identity(host: &str, sysroot: &Path) -> Result<String, BuildError> {
    read_target(host, sysroot, false)
}

fn read_target(host: &str, sysroot: &Path, parallel: bool) -> Result<String, BuildError> {
    let folder = sysroot.join("lib/rustlib").join(host).join("lib");
    let files = listed(&folder, |_| true)?;
    let digests = if parallel {
        target_digests(&files)?
    } else {
        named_digests(&files)?
    };
    Ok(format!("{} {}", escaped(host.as_bytes()), digests))
}

pub fn codegen(flags: &Codegen<'_>) -> String {
    let remap = [WORKSPACE_TARGET, CACHE_TARGET]
        .map(|target| format!("{REMAP}=FOLDER={target}"))
        .join(" ");
    [
        format!("edition {}", flags.edition),
        format!("codegen {}", flags.flags.join(" ")),
        format!("lints {}", flags.lints.join(" ")),
        format!("binary {}", flags.binary.join(" ")),
        format!("remap {remap}"),
    ]
    .map(|part| escaped(part.as_bytes()))
    .join(" ")
}

pub fn runtime_identity(files: &[(&str, &str)]) -> String {
    files
        .iter()
        .map(|(name, text)| {
            format!(
                "{} {} {}",
                escaped(name.as_bytes()),
                text.len(),
                digest_of(text.as_bytes())
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn passed(values: &[(&str, OsString)]) -> String {
    values
        .iter()
        .map(|(name, value)| format!("{name}={}", escaped(value.as_encoded_bytes())))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{
        Codegen, FIELDS, Found, Inputs, KEY_DIGITS, Linker, PASSED_VARIABLES, Sdk, compiler_in,
        digest_of, escaped, file_digest,
    };
    use crate::build::{BINARY_FLAGS, BuildError, CODEGEN, EDITION, PROGRAM_LINTS};
    use crate::runtime;

    const HOST: &str = "aarch64-fixture-host";

    struct Fixture {
        folder: PathBuf,
        rustc: PathBuf,
        version: Vec<u8>,
        cc_version: Vec<u8>,
        sdk_version: Vec<u8>,
        flags: [&'static str; 6],
        runtime: Vec<(&'static str, String)>,
        passed: Vec<(&'static str, OsString)>,
    }

    impl Fixture {
        fn new(name: &str) -> Fixture {
            let folder =
                std::env::temp_dir().join(format!("pappaya-inputs-{name}-{}", std::process::id()));
            fs::create_dir(&folder).expect("a fixture folder of its own");
            let fixture = Fixture {
                rustc: compiler_in(&folder.join("sysroot")),
                folder,
                version: b"rustc 1.0.0\nhost: aarch64-fixture-host\n".to_vec(),
                cc_version: b"cc version 1".to_vec(),
                sdk_version: b"26.0".to_vec(),
                flags: CODEGEN,
                runtime: runtime::FILES
                    .iter()
                    .map(|(name, text)| (*name, text.to_string()))
                    .collect(),
                passed: PASSED_VARIABLES
                    .iter()
                    .map(|name| (*name, OsString::new()))
                    .collect(),
            };
            for (file, bytes) in [
                ("sysroot/bin/rustc", "the compiler"),
                ("sysroot/lib/librustc_driver-fixture.so", "the driver"),
                ("sysroot/lib/libother.so", "not a driver"),
                (
                    "sysroot/lib/rustlib/aarch64-fixture-host/lib/libstd.rlib",
                    "the standard library",
                ),
                ("tools/cc", "the linker"),
                ("tools/ld", "the system linker"),
                ("sdk/usr/lib/libSystem.tbd", "the system library"),
            ] {
                fixture.write(file, bytes.as_bytes());
            }
            fixture
        }

        fn path(&self, file: &str) -> PathBuf {
            self.folder.join(file)
        }

        fn write(&self, file: &str, bytes: &[u8]) {
            let placed = self.path(file);
            fs::create_dir_all(placed.parent().expect("a folder")).expect("the fixture's folder");
            fs::write(placed, bytes).expect("a fixture file");
        }

        fn read(&self) -> Result<Inputs, BuildError> {
            let runtime: Vec<(&str, &str)> = self
                .runtime
                .iter()
                .map(|(name, text)| (*name, text.as_str()))
                .collect();
            let (sysroot, cc, ld, sdk) = (
                self.path("sysroot"),
                self.path("tools/cc"),
                self.path("tools/ld"),
                self.path("sdk"),
            );
            Inputs::read(&Found {
                rustc: &self.rustc,
                version: &self.version,
                sysroot: &sysroot,
                host: HOST,
                linker: Linker {
                    cc: &cc,
                    version: &self.cc_version,
                    ld: Some(&ld),
                },
                sdk: Some(Sdk {
                    path: &sdk,
                    version: &self.sdk_version,
                }),
                codegen: Codegen {
                    edition: EDITION,
                    flags: &self.flags,
                    lints: &PROGRAM_LINTS,
                    binary: &BINARY_FLAGS,
                },
                runtime: &runtime,
                passed: &self.passed,
            })
        }

        fn inputs(&self) -> Inputs {
            self.read().expect("every fixture input is readable")
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    fn changed_fields(before: &Inputs, after: &Inputs) -> Vec<String> {
        before
            .render()
            .lines()
            .zip(after.render().lines())
            .filter(|(one, other)| one != other)
            .map(|(one, _)| one.split_once('=').expect("key=value").0.to_string())
            .collect()
    }

    fn same_length_edit(text: &mut String) {
        let length = text.len();
        let replaced = if text.starts_with('u') { "v" } else { "u" };
        text.replace_range(0..1, replaced);
        assert_eq!(text.len(), length);
    }

    #[test]
    fn the_manifest_is_one_line_per_field_in_a_fixed_order_and_its_key_is_sha_256() {
        let fixture = Fixture::new("order");
        let inputs = fixture.inputs();
        let rendered = inputs.render();
        let names: Vec<&str> = rendered
            .lines()
            .map(|line| line.split_once('=').expect("key=value").0)
            .collect();
        assert_eq!(names, FIELDS);
        assert_eq!(inputs.field("manifest"), Some("1"));
        assert_eq!(inputs.key().len(), KEY_DIGITS);
        assert_eq!(
            digest_of(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(inputs.key(), digest_of(rendered.as_bytes()));
        assert_eq!(inputs.key(), fixture.inputs().key());
    }

    #[test]
    fn each_production_field_has_a_fixture_that_changes_the_key_and_no_other_line() {
        type Change = fn(&mut Fixture);
        let cases: [(&str, &str, Change); 12] = [
            ("rustc", "same-path-rustc", |fixture| {
                fixture.write("sysroot/bin/rustc", b"another compiler, same -vV");
            }),
            ("rustc", "driver", |fixture| {
                fixture.write("sysroot/lib/librustc_driver-fixture.so", b"the drivex");
            }),
            ("rustc", "version", |fixture| {
                fixture.version.extend_from_slice(b"commit-hash: other\n");
            }),
            ("linker", "same-path-cc", |fixture| {
                fixture.write("tools/cc", b"another linker, same --version");
            }),
            ("linker", "ld", |fixture| {
                fixture.write("tools/ld", b"another system linker");
            }),
            ("sdk", "system-library", |fixture| {
                fixture.write("sdk/usr/lib/libSystem.tbd", b"the system librarx");
            }),
            ("sdk", "sdk-version", |fixture| {
                fixture.sdk_version = b"26.1".to_vec();
            }),
            ("target", "standard-library", |fixture| {
                fixture.write(
                    "sysroot/lib/rustlib/aarch64-fixture-host/lib/libstd.rlib",
                    b"the standard librarx",
                );
            }),
            ("codegen", "codegen", |fixture| {
                fixture.flags[1] = "opt-level=2";
            }),
            ("runtime", "runtime", |fixture| {
                same_length_edit(&mut fixture.runtime[1].1);
            }),
            ("env", "sdkroot", |fixture| {
                fixture.passed[0].1 = OsString::from("/Library/Developer/SDK");
            }),
            ("env", "deployment-target", |fixture| {
                fixture.passed[2].1 = OsString::from("15.0");
            }),
        ];
        for (field, name, change) in cases {
            let mut fixture = Fixture::new(name);
            let before = fixture.inputs();
            change(&mut fixture);
            let after = fixture.inputs();
            assert_ne!(after.key(), before.key(), "{name}");
            assert_eq!(changed_fields(&before, &after), [field], "{name}");
        }
    }

    #[test]
    fn a_file_outside_the_chosen_ones_changes_nothing() {
        let fixture = Fixture::new("unchosen");
        let before = fixture.inputs();
        fixture.write("sysroot/lib/libother.so", b"still not a driver");
        assert_eq!(fixture.inputs(), before);
    }

    #[test]
    fn a_launcher_and_the_compiler_it_runs_are_both_measured() {
        let mut fixture = Fixture::new("launcher");
        fixture.write("tools/rustup", b"the launcher");
        fixture.rustc = fixture.path("tools/rustup");
        let before = fixture.inputs();
        let rustc = before.field("rustc").expect("a rustc field").to_string();
        for file in ["tools/rustup", "sysroot/bin/rustc"] {
            let canonical = fs::canonicalize(fixture.path(file)).expect("the file");
            assert!(rustc.contains(&escaped(canonical.as_os_str().as_encoded_bytes())));
        }
        fixture.write("sysroot/bin/rustc", b"the compiler behind the launcher");
        let after = fixture.inputs();
        assert_eq!(changed_fields(&before, &after), ["rustc"]);
    }

    #[test]
    fn version_and_environment_bytes_are_hashed_as_they_are_not_as_lossy_text() {
        let mut fixture = Fixture::new("bytes");
        fixture.version = b"rustc 1.0.0 \xff\n".to_vec();
        let before = fixture.inputs();
        fixture.version = b"rustc 1.0.0 \xfe\n".to_vec();
        assert_eq!(changed_fields(&before, &fixture.inputs()), ["rustc"]);
        fixture.cc_version = b"cc \xff".to_vec();
        let one = fixture.inputs();
        fixture.cc_version = b"cc \xfe".to_vec();
        assert_eq!(changed_fields(&one, &fixture.inputs()), ["linker"]);
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            fixture.passed[1].1 = OsString::from_vec(b"/Developer\xff".to_vec());
            let one = fixture.inputs();
            fixture.passed[1].1 = OsString::from_vec(b"/Developer\xfe".to_vec());
            let other = fixture.inputs();
            assert_eq!(changed_fields(&one, &other), ["env"]);
            assert!(one.render().contains("DEVELOPER_DIR=/Developer\\xff"));
        }
    }

    #[test]
    fn no_value_can_hold_a_line_end_or_a_separating_space() {
        let shown = escaped(b"a\nb\rc\\d e\xff");
        assert_eq!(shown, "a\\nb\\rc\\\\d\\se\\xff");
        assert!(!shown.contains(['\n', '\r', ' ']));
    }

    #[test]
    fn target_files_are_sorted_and_measured_by_contents_on_each_read() {
        let fixture = Fixture::new("target-order");
        let first = "sysroot/lib/rustlib/aarch64-fixture-host/lib/liba.rlib";
        fixture.write(first, b"one");
        let before = fixture.inputs();
        let target = format!(
            "{HOST} liba.rlib {} libstd.rlib {}",
            digest_of(b"one"),
            digest_of(b"the standard library")
        );
        assert_eq!(before.field("target"), Some(target.as_str()));
        fixture.write(first, b"two");
        assert_eq!(changed_fields(&before, &fixture.inputs()), ["target"]);
    }

    #[test]
    fn each_file_in_a_group_has_its_own_digest_through_the_last_byte() {
        let fixture = Fixture::new("group-contents");
        let exact = vec![0x51; super::CHUNK];
        fixture.write("exact", &exact);
        let mut large = vec![0xab; super::CHUNK * 2];
        large.extend_from_slice(b"tail");
        fixture.write("large", &large);
        fixture.write("empty", b"");
        fixture.write("short", b"x");
        let files = [
            (fixture.path("exact"), exact.len() as u64),
            (fixture.path("large"), large.len() as u64),
            (fixture.path("empty"), 0),
            (fixture.path("short"), 1),
        ];
        let expected = format!(
            "exact {} large {} empty {} short {}",
            digest_of(&exact),
            digest_of(&large),
            digest_of(b""),
            digest_of(b"x")
        );
        assert_eq!(super::named_digests(&files).unwrap(), expected);
        assert_eq!(super::target_digests(&files).unwrap(), expected);
        fs::remove_file(&files[2].0).unwrap();
        let error = super::named_digests(&files).unwrap_err();
        assert_eq!(error.exit_status(), 74);
        assert_eq!(error.path(), Some(files[2].0.as_path()));
    }

    #[test]
    fn target_groups_match_the_serial_reader_including_error_order() {
        let fixture = Fixture::new("group-order");
        let files = [
            (fixture.path("tools/cc"), 1),
            (fixture.path("sysroot/bin/rustc"), u64::MAX),
            (fixture.path("tools/ld"), 1),
        ];
        for n in 0..=files.len() {
            assert_eq!(
                super::target_digests(&files[..n]),
                super::named_digests(&files[..n])
            );
        }
        fs::remove_file(&files[0].0).expect("the first file goes");
        fs::remove_file(&files[2].0).expect("the last file goes");
        let refused = super::target_digests(&files).expect_err("the missing files are refused");
        assert_eq!(refused.path(), Some(files[0].0.as_path()));
    }

    #[test]
    fn concurrent_input_failures_follow_manifest_order() {
        let fixture = Fixture::new("priority");
        let absent = [
            fixture.path("sysroot/bin/rustc"),
            fixture.path("tools/cc"),
            fixture.path("sdk/usr/lib/libSystem.tbd"),
            fixture.path("sysroot/lib/rustlib/aarch64-fixture-host/lib"),
        ];
        for path in &absent {
            fs::rename(path, path.with_extension("hidden")).expect("the input moves aside");
        }
        for path in &absent {
            let refused = fixture.read().expect_err("one or more inputs are missing");
            assert_eq!(refused.exit_status(), 74);
            assert_eq!(refused.path(), Some(path.as_path()));
            fs::rename(path.with_extension("hidden"), path).expect("the input returns");
        }
        fixture.inputs();
    }

    #[test]
    fn a_file_that_cannot_be_read_is_refused_naming_it() {
        let fixture = Fixture::new("missing");
        let missing = fixture.path("libSystem.tbd");
        let refused = file_digest(&missing).expect_err("a missing file has no digest");
        assert!(
            refused.to_string().contains(&missing.display().to_string()),
            "{refused}"
        );
        assert_eq!(refused.exit_status(), 74);
        fs::remove_file(fixture.path("sdk/usr/lib/libSystem.tbd")).expect("the SDK loses a file");
        let refused = fixture.read().expect_err("a missing SDK file refuses");
        assert!(refused.to_string().contains("libSystem.tbd"), "{refused}");
        assert_eq!(refused.exit_status(), 74);
    }

    #[cfg(unix)]
    #[test]
    fn an_entry_whose_file_cannot_be_looked_up_is_refused_not_skipped() {
        let fixture = Fixture::new("dangling");
        let dangling = fixture.path("sysroot/lib/librustc_driver-gone.so");
        std::os::unix::fs::symlink(fixture.path("nowhere"), &dangling).expect("a dangling link");
        let refused = fixture
            .read()
            .expect_err("a driver that cannot be read refuses");
        assert!(
            refused
                .to_string()
                .contains(&dangling.display().to_string()),
            "{refused}"
        );
        assert_eq!(refused.exit_status(), 74);
        fs::remove_file(&dangling).expect("the link goes");
        let standard = fixture.path("sysroot/lib/rustlib/aarch64-fixture-host/lib/libgone.rlib");
        std::os::unix::fs::symlink(Path::new("/pappaya-nowhere"), &standard)
            .expect("a dangling link");
        let refused = fixture
            .read()
            .expect_err("a library that cannot be read refuses");
        assert!(refused.to_string().contains("libgone.rlib"), "{refused}");
        assert_eq!(refused.exit_status(), 74);
    }
}
