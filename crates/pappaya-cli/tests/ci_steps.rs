mod executable;

use saphyr::{LoadableYamlNode, YamlOwned};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

const OVERRIDES: [&str; 5] = [
    "PAPPAYA_ONLY_STEPS",
    "PAPPAYA_REQUIRED_TESTS",
    "PAPPAYA_TEST_ARGS",
    "PAPPAYA_STEP_OUTPUT",
    "PAPPAYA_OSV_DATABASE",
];
const ADVISORY: &str = "RUSTSEC-2022-0013";
const DISPATCHED: &str = "1111111111111111111111111111111111111111";
const OTHER_COMMIT: &str = "2222222222222222222222222222222222222222";

static NEXT_FOLDER: AtomicUsize = AtomicUsize::new(0);

struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        let folder = std::env::temp_dir().join(format!(
            "pappaya-ci-steps-{}-{}",
            std::process::id(),
            NEXT_FOLDER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&folder).expect("a fresh folder");
        Folder(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn steps(only: Option<&str>, output: &Path, path: Option<&Path>) -> Output {
    steps_with(only, output, path, &[])
}

fn steps_with(
    only: Option<&str>,
    output: &Path,
    path: Option<&Path>,
    extra: &[(&str, &str)],
) -> Output {
    let mut command = Command::new("bash");
    command.arg(repo_root().join("ci/steps.sh"));
    for name in OVERRIDES {
        command.env_remove(name);
    }
    command.env("PAPPAYA_STEP_OUTPUT", output);
    command.envs(extra.iter().copied());
    if let Some(only) = only {
        command.env("PAPPAYA_ONLY_STEPS", only);
    }
    if let Some(folder) = path {
        let inherited = std::env::var("PATH").unwrap_or_default();
        command.env("PATH", format!("{}:{inherited}", folder.display()));
    }
    command.output().expect("bash starts")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn expect_files(folder: &Path) -> usize {
    fs::read_dir(folder)
        .expect("a readable conformance folder")
        .map(|entry| entry.expect("a folder entry").path())
        .map(|path| {
            if path.is_dir() {
                expect_files(&path)
            } else {
                usize::from(path.extension().is_some_and(|ext| ext == "expect"))
            }
        })
        .sum()
}

fn fake_tool(folder: &Path, name: &str, script: &str) -> PathBuf {
    let bin = folder.join("bin");
    executable::write(&bin.join(name), &format!("#!/bin/sh\n{script}"));
    bin
}

fn fake_cargo(folder: &Path, report: &str) -> PathBuf {
    fake_tool(folder, "cargo", &format!("printf '{report}'\n"))
}

fn report_of(passed: usize) -> String {
    format!("PASS {passed}\\nFAIL 0\\nUNTESTED: none\\nUNTESTED CODES: none\\n")
}

#[test]
fn a_package_reading_input_cannot_skip_the_next_manifest() {
    let folder = Folder::new();
    let bin = fake_tool(
        &folder.0,
        "cargo",
        r#"case "$1:$2" in
    run:*) printf 'one folder/Cargo.toml\000two/Cargo.toml\000' ;;
    test:--workspace) exit 0 ;;
    test:--manifest-path)
        printf 'tested %s\n' "$3"
        case "$3" in
            "one folder/Cargo.toml") cat >/dev/null ;;
            two/Cargo.toml) exit 11 ;;
            *) exit 12 ;;
        esac ;;
    *) exit 13 ;;
esac
"#,
    );
    let output = steps(Some("3"), &folder.0, Some(&bin));
    let report = stdout(&output);
    assert_eq!(output.status.code(), Some(1), "{report}");
    assert!(report.contains("tested one folder/Cargo.toml\ntested two/Cargo.toml\n"));
    assert!(report.contains("step 3 test: exit 1"));
}

#[test]
fn an_unknown_or_empty_step_selection_is_refused() {
    for only in ["9", "0", "7", "six", "6 9", "", "  "] {
        let folder = Folder::new();
        let output = steps(Some(only), &folder.0, None);
        assert_eq!(
            output.status.code(),
            Some(2),
            "PAPPAYA_ONLY_STEPS={only:?} was not refused:\n{}",
            stdout(&output)
        );
        assert!(
            stderr(&output).contains("the steps are 1 to 6"),
            "{}",
            stderr(&output)
        );
        assert!(
            !stdout(&output).contains("step "),
            "a step ran for PAPPAYA_ONLY_STEPS={only:?}:\n{}",
            stdout(&output)
        );
    }
}

#[test]
fn a_selected_step_is_announced_as_a_diagnostic_run() {
    let folder = Folder::new();
    let bin = fake_cargo(
        &folder.0,
        &report_of(expect_files(&repo_root().join("conformance"))),
    );
    let output = steps(Some("4"), &folder.0, Some(&bin));
    assert!(output.status.success(), "{}", stdout(&output));
    assert!(
        stdout(&output).starts_with("diagnostic: PAPPAYA_ONLY_STEPS=4\n"),
        "{}",
        stdout(&output)
    );
    assert!(!stdout(&output).contains("step 5"), "{}", stdout(&output));
}

#[test]
fn a_conformance_run_one_short_of_the_expect_files_fails_step_four() {
    let folder = Folder::new();
    let count = expect_files(&repo_root().join("conformance"));
    let bin = fake_cargo(&folder.0, &report_of(count - 1));
    let output = steps(Some("4"), &folder.0, Some(&bin));
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    let shown = stdout(&output);
    assert!(
        shown.contains(&format!(
            "conformance: PASS {} is not the {count} .expect files",
            count - 1
        )),
        "{shown}"
    );
    assert!(shown.contains("step 4 conformance: exit 1"), "{shown}");
}

#[test]
fn a_conformance_run_that_covers_every_expect_file_passes_step_four() {
    let folder = Folder::new();
    let count = expect_files(&repo_root().join("conformance"));
    let bin = fake_cargo(&folder.0, &report_of(count));
    let output = steps(Some("4"), &folder.0, Some(&bin));
    assert!(output.status.success(), "{}", stdout(&output));
    assert!(stdout(&output).contains(&format!(
        "conformance: PASS {count} of {count} .expect files"
    )));
    assert!(stdout(&output).contains("step 4 conformance: exit 0"));
}

#[test]
fn a_conformance_report_that_cannot_be_written_fails_step_four() {
    let folder = Folder::new();
    let count = expect_files(&repo_root().join("conformance"));
    let bin = fake_cargo(&folder.0, &report_of(count));
    fs::create_dir_all(folder.0.join("conformance.txt")).expect("a folder in the report's place");
    let output = steps(Some("4"), &folder.0, Some(&bin));
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("conformance: its output could not be written"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn a_conformance_report_with_no_pass_line_fails_step_four() {
    let folder = Folder::new();
    let bin = fake_cargo(
        &folder.0,
        "FAIL 0\\nUNTESTED: none\\nUNTESTED CODES: none\\n",
    );
    let output = steps(Some("4"), &folder.0, Some(&bin));
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("conformance: the report has no PASS line"),
        "{}",
        stdout(&output)
    );
}

fn pinned_osv_scanner() -> String {
    fs::read_to_string(repo_root().join("ci/osv-scanner.txt"))
        .expect("ci/osv-scanner.txt is readable")
        .lines()
        .next()
        .expect("a first line naming the release")
        .to_string()
}

fn locked_packages() -> usize {
    fs::read_to_string(repo_root().join("Cargo.lock"))
        .expect("Cargo.lock is readable")
        .lines()
        .filter(|line| *line == "[[package]]")
        .count()
}

const REFUSED: i32 = 2;
const FIXTURE_MISSED: i32 = 3;
const SCAN_FAILED: i32 = 4;
const PACKAGES_MISSED: i32 = 5;
const NOT_CLEAN: i32 = 6;
const REPORT_UNUSABLE: i32 = 7;
const FIXTURE_ALIASES: [&str; 2] = ["GHSA-m5pq-gvj9-9vr8", "CVE-2022-24713"];

struct Scan {
    status: i32,
    report: Option<String>,
}

fn package(name: &str, version: &str, advisories: &[(&str, &[&str])]) -> serde_json::Value {
    let vulnerabilities: Vec<serde_json::Value> = advisories
        .iter()
        .map(|(id, aliases)| serde_json::json!({ "id": id, "aliases": aliases }))
        .collect();
    serde_json::json!({
        "package": { "name": name, "version": version, "ecosystem": "crates.io" },
        "vulnerabilities": vulnerabilities,
    })
}

fn osv_report(packages: Vec<serde_json::Value>) -> String {
    serde_json::json!({
        "results": [{ "source": { "path": "/repo/a.lock", "type": "lockfile" }, "packages": packages }]
    })
    .to_string()
}

fn fixture_report(name: &str, version: &str, id: &str, aliases: &[&str]) -> Option<String> {
    Some(osv_report(vec![package(name, version, &[(id, aliases)])]))
}

fn red_fixture() -> Scan {
    Scan {
        status: 1,
        report: fixture_report("regex", "1.5.4", ADVISORY, &FIXTURE_ALIASES),
    }
}

fn clean_lockfile(packages: usize) -> Scan {
    Scan {
        status: 0,
        report: Some(osv_report(
            (0..packages)
                .map(|n| package(&format!("crate-{n}"), "1.0.0", &[]))
                .collect(),
        )),
    }
}

fn fake_osv_scanner(folder: &Path, version: &str, fixture: &Scan, lockfile: &Scan) -> PathBuf {
    let canned = folder.join("canned");
    fs::create_dir_all(&canned).expect("a folder for the canned reports");
    for (name, scan) in [("fixture.json", fixture), ("lockfile.json", lockfile)] {
        if let Some(report) = &scan.report {
            fs::write(canned.join(name), report).expect("a canned report");
        }
    }
    let calls = folder.join("calls.txt");
    fake_tool(
        folder,
        "osv-scanner",
        &format!(
            "if [ \"$1\" = --version ]; then\n  printf 'osv-scanner version: {version}\\nosv-scalibr version: 0.5.3\\n'\n  exit 0\nfi\nprintf '%s | database %s\\n' \"$*\" \"${{OSV_SCANNER_LOCAL_DB_CACHE_DIRECTORY:-none}}\" >> '{calls}'\nreport=\nlockfile=\nwhile [ \"$#\" -gt 0 ]; do\n  case \"$1\" in\n    --output-file) report=$2; shift ;;\n    --lockfile) lockfile=$2; shift ;;\n  esac\n  shift\ndone\ncase \"$lockfile\" in\n  *advisory.lock) canned='{canned}/fixture.json'; status={} ;;\n  *) canned='{canned}/lockfile.json'; status={} ;;\nesac\nif [ -n \"$report\" ] && [ -f \"$canned\" ]; then cp \"$canned\" \"$report\"; fi\nexit \"$status\"\n",
            fixture.status,
            lockfile.status,
            calls = calls.display(),
            canned = canned.display(),
        ),
    )
}

fn step_six_in(
    folder: &Folder,
    version: &str,
    fixture: &Scan,
    lockfile: &Scan,
    extra: &[(&str, &str)],
) -> Output {
    let bin = fake_osv_scanner(&folder.0, version, fixture, lockfile);
    steps_with(Some("6"), &folder.0, Some(&bin), extra)
}

fn step_six(version: &str, fixture: &Scan, lockfile: &Scan) -> Output {
    step_six_in(&Folder::new(), version, fixture, lockfile, &[])
}

fn scans(folder: &Folder) -> Vec<String> {
    fs::read_to_string(folder.0.join("calls.txt"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

fn scan_call(folder: &Folder, report: &str, offline: bool, lockfile: &str) -> String {
    format!(
        "scan source --config ci/osv-scanner.toml --format json --all-packages --output-file {}{} --lockfile Cargo.lock:{lockfile} | database {}",
        folder.0.join(report).display(),
        if offline {
            " --offline-vulnerabilities"
        } else {
            ""
        },
        if offline { "/gate/osv" } else { "none" },
    )
}

fn step_six_failed(output: &Output, status: i32) {
    let shown = stdout(output);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(
        shown
            .lines()
            .any(|line| line == format!("step 6 vulnerabilities: exit {status}")),
        "not exit {status}:\n{shown}"
    );
    assert!(
        shown
            .lines()
            .any(|line| line.starts_with("vulnerabilities: ")),
        "{shown}"
    );
}

#[test]
fn the_scanner_configuration_ignores_nothing() {
    assert_eq!(
        fs::read_to_string(repo_root().join("ci/osv-scanner.toml"))
            .expect("ci/osv-scanner.toml is readable"),
        "IgnoredVulns = []\nPackageOverrides = []\n"
    );
}

#[test]
fn step_six_refuses_an_osv_scanner_that_is_not_the_pinned_release() {
    let folder = Folder::new();
    let output = step_six_in(
        &folder,
        "0.0.0",
        &red_fixture(),
        &clean_lockfile(locked_packages()),
        &[],
    );
    step_six_failed(&output, REFUSED);
    assert_eq!(scans(&folder), Vec::<String>::new());
}

#[test]
fn step_six_fails_when_the_fixture_advisory_is_not_reported() {
    let packages = locked_packages();
    let missed = [
        Scan {
            status: 0,
            report: red_fixture().report,
        },
        Scan {
            status: 1,
            report: fixture_report("regex", "1.5.4", "RUSTSEC-2099-0001", &[]),
        },
        Scan {
            status: 1,
            report: fixture_report("regex", "1.5.5", ADVISORY, &FIXTURE_ALIASES),
        },
        Scan {
            status: 1,
            report: fixture_report("fancy-regex", "1.5.4", ADVISORY, &FIXTURE_ALIASES),
        },
        Scan {
            status: 127,
            report: None,
        },
    ];
    for fixture in missed {
        let output = step_six(&pinned_osv_scanner(), &fixture, &clean_lockfile(packages));
        step_six_failed(&output, FIXTURE_MISSED);
    }
}

#[test]
fn step_six_accepts_the_fixture_advisory_by_an_alias() {
    let fixture = Scan {
        status: 1,
        report: fixture_report("regex", "1.5.4", "GHSA-m5pq-gvj9-9vr8", &[ADVISORY]),
    };
    let output = step_six(
        &pinned_osv_scanner(),
        &fixture,
        &clean_lockfile(locked_packages()),
    );
    assert!(output.status.success(), "{}", stdout(&output));
}

#[test]
fn step_six_fails_when_the_lockfile_scan_fails() {
    let lockfile = Scan {
        status: 127,
        report: None,
    };
    let output = step_six(&pinned_osv_scanner(), &red_fixture(), &lockfile);
    step_six_failed(&output, SCAN_FAILED);
}

#[test]
fn step_six_fails_when_the_scan_misses_a_locked_package() {
    let output = step_six(
        &pinned_osv_scanner(),
        &red_fixture(),
        &clean_lockfile(locked_packages() - 1),
    );
    step_six_failed(&output, PACKAGES_MISSED);
}

#[test]
fn step_six_fails_on_an_advisory_in_the_workspace_lockfile() {
    let mut packages: Vec<serde_json::Value> = (1..locked_packages())
        .map(|n| package(&format!("crate-{n}"), "1.0.0", &[]))
        .collect();
    packages.push(package("regex", "1.5.4", &[(ADVISORY, &FIXTURE_ALIASES)]));
    let report = osv_report(packages);
    for status in [1, 0] {
        let lockfile = Scan {
            status,
            report: Some(report.clone()),
        };
        let output = step_six(&pinned_osv_scanner(), &red_fixture(), &lockfile);
        step_six_failed(&output, NOT_CLEAN);
    }
}

#[test]
fn step_six_reads_no_report_left_by_an_earlier_run() {
    let packages = locked_packages();
    let silent = |status| Scan {
        status,
        report: None,
    };
    for (fixture, lockfile) in [
        (silent(1), clean_lockfile(packages)),
        (red_fixture(), silent(0)),
    ] {
        let folder = Folder::new();
        fs::write(
            folder.0.join("advisory.json"),
            red_fixture().report.expect("a report"),
        )
        .expect("an earlier fixture report");
        fs::write(
            folder.0.join("vulnerabilities.json"),
            clean_lockfile(packages).report.expect("a report"),
        )
        .expect("an earlier lockfile report");
        let output = step_six_in(&folder, &pinned_osv_scanner(), &fixture, &lockfile, &[]);
        step_six_failed(&output, REPORT_UNUSABLE);
    }
}

#[test]
fn step_six_fails_when_a_report_cannot_be_written() {
    for (blocked, scanned) in [("advisory.json", 0), ("vulnerabilities.json", 1)] {
        let folder = Folder::new();
        fs::create_dir_all(folder.0.join(blocked)).expect("a folder in the report's place");
        let output = step_six_in(
            &folder,
            &pinned_osv_scanner(),
            &red_fixture(),
            &clean_lockfile(locked_packages()),
            &[],
        );
        step_six_failed(&output, REPORT_UNUSABLE);
        assert_eq!(scans(&folder).len(), scanned, "{blocked}");
    }
}

#[test]
fn step_six_passes_on_a_red_fixture_and_a_clean_lockfile() {
    let packages = locked_packages();
    let folder = Folder::new();
    let output = step_six_in(
        &folder,
        &pinned_osv_scanner(),
        &red_fixture(),
        &clean_lockfile(packages),
        &[],
    );
    let shown = stdout(&output);
    assert!(output.status.success(), "{shown}");
    for line in [
        format!(
            "vulnerabilities: osv-scanner {}, the pinned release",
            pinned_osv_scanner()
        ),
        format!("vulnerabilities: ci/fixtures/advisory.lock fails with {ADVISORY}, as it must"),
        format!("vulnerabilities: Cargo.lock, {packages} packages, no advisory"),
        "step 6 vulnerabilities: exit 0".to_string(),
    ] {
        assert!(
            shown.lines().any(|shown_line| shown_line == line),
            "no line {line:?}:\n{shown}"
        );
    }
    assert_eq!(
        scans(&folder),
        [
            scan_call(&folder, "advisory.json", false, "ci/fixtures/advisory.lock"),
            scan_call(&folder, "vulnerabilities.json", false, "Cargo.lock"),
        ]
    );
}

#[test]
fn step_six_scans_offline_when_given_a_database() {
    let folder = Folder::new();
    let output = step_six_in(
        &folder,
        &pinned_osv_scanner(),
        &red_fixture(),
        &clean_lockfile(locked_packages()),
        &[("PAPPAYA_OSV_DATABASE", "/gate/osv")],
    );
    let shown = stdout(&output);
    assert!(output.status.success(), "{shown}");
    assert!(
        shown
            .lines()
            .any(|line| line == "vulnerabilities: offline, with the database in /gate/osv"),
        "{shown}"
    );
    assert!(
        !shown.contains("diagnostic: PAPPAYA_OSV_DATABASE"),
        "{shown}"
    );
    assert_eq!(
        scans(&folder),
        [
            scan_call(&folder, "advisory.json", true, "ci/fixtures/advisory.lock"),
            scan_call(&folder, "vulnerabilities.json", true, "Cargo.lock"),
        ]
    );
}

fn workflow() -> YamlOwned {
    let text = fs::read_to_string(repo_root().join(".github/workflows/ci.yml"))
        .expect("a readable .github/workflows/ci.yml");
    let mut documents = YamlOwned::load_from_str(&text).expect("ci.yml is valid YAML");
    assert_eq!(documents.len(), 1, "ci.yml holds one YAML document");
    documents.remove(0)
}

fn field<'a>(node: &'a YamlOwned, key: &str) -> &'a YamlOwned {
    node.as_mapping_get(key)
        .unwrap_or_else(|| panic!("ci.yml has no {key:?} where the test looks for it"))
}

fn text_of<'a>(node: &'a YamlOwned, key: &str) -> &'a str {
    field(node, key)
        .as_str()
        .unwrap_or_else(|| panic!("ci.yml's {key:?} is not text"))
}

fn keys(node: &YamlOwned) -> Vec<&str> {
    node.as_mapping()
        .expect("ci.yml has a mapping where the test looks for one")
        .keys()
        .map(|key| key.as_str().expect("a text key"))
        .collect()
}

fn workflow_steps(workflow: &YamlOwned) -> &[YamlOwned] {
    let jobs = field(workflow, "jobs");
    assert_eq!(keys(jobs), ["checks"]);
    field(field(jobs, "checks"), "steps")
        .as_sequence()
        .expect("the job's steps are a list")
}

#[test]
fn the_workflow_runs_only_when_dispatched_with_the_head_to_check() {
    let workflow = workflow();
    let triggers = field(&workflow, "on");
    assert_eq!(keys(triggers), ["workflow_dispatch"]);
    let inputs = field(field(triggers, "workflow_dispatch"), "inputs");
    assert_eq!(keys(inputs), ["head"]);
    let head = field(inputs, "head");
    assert_eq!(field(head, "required").as_bool(), Some(true));
    assert_eq!(text_of(head, "type"), "string");
}

#[test]
fn the_workflow_fails_unless_it_checked_out_the_dispatched_head() {
    let workflow = workflow();
    let steps = workflow_steps(&workflow);
    let checkout = &steps[0];
    assert!(text_of(checkout, "uses").starts_with("actions/checkout@"));
    assert_eq!(text_of(field(checkout, "with"), "ref"), "${{ github.sha }}");
    let check = &steps[1];
    assert_eq!(keys(check), ["name", "env", "run"]);
    let env = field(check, "env");
    assert_eq!(keys(env), ["EXPECTED"]);
    assert_eq!(text_of(env, "EXPECTED"), "${{ inputs.head }}");
    let script = text_of(check, "run");

    let same = head_check(script, Some(DISPATCHED), DISPATCHED);
    assert!(same.status.success(), "{}", stderr(&same));
    assert_eq!(
        stdout(&same),
        format!("expected {DISPATCHED}\nchecked out {DISPATCHED}\n")
    );

    let other = head_check(script, Some(OTHER_COMMIT), DISPATCHED);
    assert_eq!(other.status.code(), Some(1));
    assert_eq!(
        stdout(&other),
        format!("expected {DISPATCHED}\nchecked out {OTHER_COMMIT}\n")
    );

    let empty = head_check(script, Some(DISPATCHED), "");
    assert_eq!(empty.status.code(), Some(1));

    let unreadable = head_check(script, None, DISPATCHED);
    assert_eq!(unreadable.status.code(), Some(128));
    assert_eq!(stdout(&unreadable), "");
}

fn head_check(script: &str, checked_out: Option<&str>, expected: &str) -> Output {
    let folder = Folder::new();
    let git = match checked_out {
        Some(commit) => format!("printf '%s\\n' {commit}\n"),
        None => "echo 'fatal: not a git repository' >&2\nexit 128\n".to_owned(),
    };
    let bin = fake_tool(&folder.0, "git", &git);
    let inherited = std::env::var("PATH").unwrap_or_default();
    Command::new("bash")
        .args(["-e", "-c", script])
        .env("EXPECTED", expected)
        .env("PATH", format!("{}:{inherited}", bin.display()))
        .output()
        .expect("bash starts")
}

#[test]
fn a_newer_dispatch_on_the_same_ref_cancels_the_older_run() {
    let workflow = workflow();
    let concurrency = field(&workflow, "concurrency");
    assert_eq!(text_of(concurrency, "group"), "ci-${{ github.ref }}");
    assert_eq!(
        field(concurrency, "cancel-in-progress").as_bool(),
        Some(true)
    );
}
