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
const SIX_PASSES: &str = "step 1 fmt: exit 0\nstep 2 clippy: exit 0\nstep 3 test: exit 0\nstep 4 conformance: exit 0\nstep 5 required-tests: exit 0\nstep 6 vulnerabilities: exit 0\n";

const OFFLINE_RECORDS: [&str; 5] = [
    "control: the probe ran and its connection was refused",
    "sum.pap, cold, with a new empty cache: built",
    "sum.pap, warm, with the same cache: built",
    "e1-glossary-file, cold, with a new empty cache: built",
    "e1-glossary-file, warm, with the same cache: built",
];

fn offline_records(system: &str) -> String {
    OFFLINE_RECORDS
        .map(|record| format!("offline: {system}, with no network: {record}\n"))
        .concat()
}

static NEXT_FOLDER: AtomicUsize = AtomicUsize::new(0);

struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        let folder = std::env::temp_dir().join(format!(
            "pappaya-gate-script-{}-{}",
            std::process::id(),
            NEXT_FOLDER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&folder).expect("a fresh folder");
        Folder(folder)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn gate_script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ci/gate.sh")
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "gate test")
        .env("GIT_AUTHOR_EMAIL", "gate@example.invalid")
        .env("GIT_COMMITTER_NAME", "gate test")
        .env("GIT_COMMITTER_EMAIL", "gate@example.invalid")
        .output()
        .expect("git starts");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

struct Repo {
    folder: Folder,
    commits: Vec<String>,
}

impl Repo {
    fn new() -> Repo {
        let folder = Folder::new();
        let dir = folder.path("repo");
        fs::create_dir_all(dir.join("ci")).expect("a ci folder");
        fs::copy(gate_script(), dir.join("ci/gate.sh")).expect("a copy of the gate");
        fs::write(dir.join(".gitignore"), "target/\n").expect("a .gitignore");
        git(&dir, &["init", "--quiet"]);
        let mut repo = Repo {
            folder,
            commits: Vec::new(),
        };
        repo.commit("first\n");
        repo.commit("committed\n");
        repo
    }

    fn dir(&self) -> PathBuf {
        self.folder.path("repo")
    }

    fn commit(&mut self, text: &str) {
        let dir = self.dir();
        fs::write(dir.join("a.txt"), text).expect("a tracked file");
        git(&dir, &["add", "--all"]);
        let tree = git(&dir, &["write-tree"]);
        let mut args = vec!["commit-tree", "--no-gpg-sign", "-m", "a commit"];
        if let Some(parent) = self.commits.last() {
            args.extend(["-p", parent.as_str()]);
        }
        args.push(&tree);
        let commit = git(&dir, &args);
        git(&dir, &["update-ref", "HEAD", &commit]);
        self.commits.push(commit);
    }

    fn head(&self) -> &str {
        self.commits.last().expect("a commit")
    }

    fn tree(&self) -> String {
        git(
            &self.dir(),
            &["rev-parse", &format!("{}^{{tree}}", self.head())],
        )
    }

    fn run_gate(&self, env: &[(&str, &str)]) -> Output {
        let mut command = Command::new("bash");
        command.arg(self.dir().join("ci/gate.sh"));
        for name in OVERRIDES {
            command.env_remove(name);
        }
        command.env_remove("PAPPAYA_GATE_LOGS");
        command.envs(env.iter().copied());
        command.output().expect("bash starts")
    }

    fn source_gate(&self, script: &str) -> Output {
        let out = self.folder.path("out");
        fs::create_dir_all(&out).expect("an output folder");
        Command::new("bash")
            .arg("-c")
            .arg(format!(
                "set -euo pipefail\nsource \"$GATE\"\nrepo=$REPO\nhead=$HEAD_SHA\ntree=$TREE\nsrc=$OUT/src\nlog=$OUT/gate.log\n{script}"
            ))
            .env("GATE", gate_script())
            .env("REPO", self.dir())
            .env("HEAD_SHA", self.head())
            .env("TREE", self.tree())
            .env("OTHER", &self.commits[0])
            .env("OUT", &out)
            .output()
            .expect("bash starts")
    }

    fn log(&self) -> String {
        fs::read_to_string(self.folder.path("out/gate.log")).unwrap_or_default()
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn refused(output: &Output, why: &str) {
    assert_eq!(
        output.status.code(),
        Some(2),
        "not refused: {}{}",
        stdout(output),
        stderr(output)
    );
    assert!(stderr(output).contains(why), "{}", stderr(output));
}

fn voided(repo: &Repo, output: &Output, why: &str) {
    assert_eq!(
        output.status.code(),
        Some(3),
        "not void: {}{}",
        stdout(output),
        stderr(output)
    );
    let log = repo.log();
    assert!(log.contains(why), "{log}");
    assert!(log.contains(&format!("GATE VOID {}", repo.head())), "{log}");
    assert!(!log.contains("GATE PASS"), "{log}");
}

#[test]
fn the_gate_refuses_each_step_override() {
    let repo = Repo::new();
    for name in OVERRIDES {
        let output = repo.run_gate(&[(name, "5")]);
        refused(&output, &format!("{name} is set"));
    }
    let output = repo.run_gate(&[("PAPPAYA_TEST_ARGS", "")]);
    refused(&output, "PAPPAYA_TEST_ARGS is set");
}

#[test]
fn the_gate_refuses_a_dirty_tree() {
    let repo = Repo::new();
    fs::write(repo.dir().join("stray.txt"), "untracked\n").expect("an untracked file");
    refused(&repo.run_gate(&[]), "the tree is not clean");
    fs::remove_file(repo.dir().join("stray.txt")).expect("the file removed");
    fs::write(repo.dir().join("a.txt"), "edited\n").expect("a tracked edit");
    refused(&repo.run_gate(&[]), "the tree is not clean");
}

#[test]
fn head_moving_while_the_state_is_read_is_refused() {
    let repo = Repo::new();
    let output = repo.source_gate(
        "git() {\n  if [ \"${3:-}\" = status ]; then command git -C \"$2\" checkout --quiet --detach \"$OTHER\"; fi\n  command git \"$@\"\n}\nclean_head \"$REPO\"\n",
    );
    refused(&output, "HEAD moved while it was read");
}

#[test]
fn a_failed_git_read_is_refused_at_the_start() {
    let repo = Repo::new();
    let output = repo.source_gate(
        "git() {\n  if [ \"${3:-}\" = status ]; then return 128; fi\n  command git \"$@\"\n}\nclean_head \"$REPO\"\n",
    );
    refused(&output, "cannot be read");
}

#[test]
fn the_checkout_is_the_commit_whatever_the_working_tree_holds() {
    let repo = Repo::new();
    fs::write(repo.dir().join("new.txt"), "untracked\n").expect("an untracked file");
    let output = repo.source_gate(
        "check_out\ncheckout_is_head \"the checkout\"\nprintf 'edited during the run\\n' > \"$REPO/a.txt\"\ncheckout_is_head \"the macOS run\"\ncat \"$src/a.txt\"\nls -A \"$src\"\n",
    );
    assert!(
        output.status.success(),
        "{}{}",
        stdout(&output),
        stderr(&output)
    );
    let shown = stdout(&output);
    assert!(shown.starts_with("committed\n"), "{shown}");
    assert!(!shown.contains("edited"), "{shown}");
    assert!(!shown.contains("new.txt"), "{shown}");
}

#[test]
fn a_change_inside_the_checkout_voids_the_run() {
    for change in [
        "printf 'changed\\n' >> \"$src/a.txt\"",
        "printf 'new\\n' > \"$src/new.txt\"",
        "git -C \"$src\" checkout --quiet --detach \"$OTHER\"",
    ] {
        let repo = Repo::new();
        let output = repo.source_gate(&format!(
            "check_out\n{change}\ncheckout_is_head \"the macOS run\"\n"
        ));
        voided(&repo, &output, "is not the commit");
    }
}

#[test]
fn a_failed_git_read_after_a_run_voids_it() {
    let repo = Repo::new();
    let output = repo.source_gate(
        "check_out\ngit() {\n  if [ \"${3:-}\" = status ]; then return 128; fi\n  command git \"$@\"\n}\ncheckout_is_head \"the macOS run\"\n",
    );
    voided(&repo, &output, "could not be read after the macOS run");
}

#[test]
fn a_checkout_that_fails_gives_no_receipt() {
    let repo = Repo::new();
    let output = repo.source_gate("printf 'in the way\\n' > \"$src\"\nisolated_checkout\n");
    voided(&repo, &output, "could not be checked out");
}

#[test]
fn a_log_that_cannot_be_written_gives_no_receipt() {
    let repo = Repo::new();
    for call in [
        "say hello",
        "printf 'step 1 fmt: exit 0\\n' > \"$OUT/steps.txt\"\nsummary_lines \"$OUT/steps.txt\"",
        "finish PASS 0",
    ] {
        let output = repo.source_gate(&format!("log=$OUT\n{call}\n"));
        assert_eq!(
            output.status.code(),
            Some(3),
            "{call}: {}{}",
            stdout(&output),
            stderr(&output)
        );
        assert!(
            stderr(&output).contains("cannot be written"),
            "{call}: {}",
            stderr(&output)
        );
        assert!(!stdout(&output).contains("GATE PASS"), "{call}");
    }
}

#[test]
fn summary_lines_copy_only_the_records_and_fail_on_an_unreadable_output() {
    let repo = Repo::new();
    let output = repo.source_gate(
        "printf 'noise\\nstep 1 fmt: exit 0\\nvulnerabilities: Cargo.lock, 78 packages, no advisory\\noffline: macOS: sum.pap, cold: built\\nmore noise\\n' > \"$OUT/steps.txt\"\nsummary_lines \"$OUT/steps.txt\"\nprintf 'noise\\n' > \"$OUT/none.txt\"\nsummary_lines \"$OUT/none.txt\"\nif summary_lines \"$OUT/missing.txt\"; then printf 'read a missing file\\n'; fi\n",
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!stdout(&output).contains("read a missing file"));
    assert_eq!(
        repo.log(),
        format!(
            "step 1 fmt: exit 0\nvulnerabilities: Cargo.lock, 78 packages, no advisory\noffline: macOS: sum.pap, cold: built\nthe output {}/missing.txt could not be read\n",
            repo.folder.path("out").display()
        )
    );
}

#[test]
fn a_run_without_six_recorded_passes_cannot_pass() {
    let repo = Repo::new();
    let partial = [
        "diagnostic: PAPPAYA_ONLY_STEPS=5\nstep 5 required-tests: exit 0\n".to_string(),
        "step 5 required-tests: exit 0\n".to_string(),
        SIX_PASSES.replace("step 3 test: exit 0\n", ""),
        SIX_PASSES.replace("step 6 vulnerabilities: exit 0\n", ""),
        format!("{SIX_PASSES}step 2 clippy: exit 0\n"),
        format!("diagnostic: PAPPAYA_TEST_ARGS=--skip x\n{SIX_PASSES}"),
        SIX_PASSES.replace("step 4 conformance: exit 0", "step 4 conformance: exit 1"),
        SIX_PASSES.replace(
            "step 6 vulnerabilities: exit 0",
            "step 6 vulnerabilities: exit 1",
        ),
    ];
    for output_text in partial.map(|steps| format!("{steps}{}", offline_records("macOS"))) {
        fs::create_dir_all(repo.folder.path("out")).expect("an output folder");
        let _ = fs::remove_file(repo.folder.path("out/gate.log"));
        fs::write(repo.folder.path("out/steps.txt"), &output_text).expect("step output");
        let output = repo.source_gate("platform_passed \"macOS arm64\" 0 \"$OUT/steps.txt\"\n");
        assert_eq!(output.status.code(), Some(1), "{output_text}");
        assert!(repo.log().contains(&format!("GATE FAIL {}", repo.head())));
    }
    fs::write(
        repo.folder.path("out/steps.txt"),
        format!("{SIX_PASSES}{}", offline_records("macOS")),
    )
    .expect("step output");
    let output = repo.source_gate(
        "platform_passed \"macOS arm64\" 0 \"$OUT/steps.txt\"\nprintf 'six passes\\n'\n",
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("six passes"));
    let output = repo.source_gate("platform_passed \"macOS arm64\" 1 \"$OUT/steps.txt\"\n");
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn a_run_without_each_offline_record_exactly_once_cannot_pass() {
    let repo = Repo::new();
    let all = offline_records("macOS");
    let mut evidence = vec![
        ("macOS arm64", "no offline record".to_string(), String::new()),
        (
            "Linux arm64",
            "a skipped test".to_string(),
            "offline: Linux: not run, since only the gate's container, which sets PAPPAYA_NETWORK=none, is known to have no network\n".to_string(),
        ),
        (
            "macOS arm64",
            "a skip beside the evidence".to_string(),
            format!("{all}offline: macOS: not run\n"),
        ),
        (
            "Linux arm64",
            "the records of the other platform".to_string(),
            all.clone(),
        ),
    ];
    for record in all.lines() {
        evidence.push((
            "macOS arm64",
            format!("missing {record}"),
            all.replace(&format!("{record}\n"), ""),
        ));
        evidence.push((
            "macOS arm64",
            format!("duplicate {record}"),
            format!("{all}{record}\n"),
        ));
    }
    for (platform, case, records) in evidence {
        let _ = fs::remove_file(repo.folder.path("out/gate.log"));
        fs::create_dir_all(repo.folder.path("out")).expect("an output folder");
        fs::write(
            repo.folder.path("out/steps.txt"),
            format!("{SIX_PASSES}{records}"),
        )
        .expect("step output");
        let output = repo.source_gate(&format!(
            "platform_passed \"{platform}\" 0 \"$OUT/steps.txt\"\nprintf 'passed\\n'\n"
        ));
        assert_eq!(output.status.code(), Some(1), "{case}: {}", stdout(&output));
        let log = repo.log();
        assert!(
            log.starts_with(&format!(
                "{platform} did not record the offline control and the offline builds"
            )),
            "{case}: {log}"
        );
        assert!(
            log.ends_with(&format!("GATE FAIL {}\n", repo.head())),
            "{case}: {log}"
        );
    }
    let _ = fs::remove_file(repo.folder.path("out/gate.log"));
    fs::write(
        repo.folder.path("out/steps.txt"),
        format!("{SIX_PASSES}{}", offline_records("Linux")),
    )
    .expect("step output");
    let output = repo
        .source_gate("platform_passed \"Linux arm64\" 0 \"$OUT/steps.txt\"\nprintf 'passed\\n'\n");
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "passed\n");
}

const FIXTURE_FINDING: &str = r#"{"results":[{"packages":[{"package":{"name":"regex","version":"1.5.4","ecosystem":"crates.io"},"vulnerabilities":[{"id":"RUSTSEC-2022-0013","aliases":["GHSA-m5pq-gvj9-9vr8"]}]}]}]}"#;
const DATABASE_SCAN: &str = "osv-scanner scan source --config ci/osv-scanner.toml --format json --all-packages --output-file /gate/report/advisory.json --offline-vulnerabilities --download-offline-databases --lockfile Cargo.lock:ci/fixtures/advisory.lock";

fn download_database(repo: &Repo, status: i32, report: Option<&str>) -> Output {
    let canned = repo.folder.path("canned.json");
    let _ = fs::remove_file(&canned);
    let _ = fs::remove_dir_all(repo.folder.path("out"));
    if let Some(report) = report {
        fs::write(&canned, report).expect("a canned report");
    }
    repo.source_gate(&format!(
        "stamp=test\nrun_dir=$OUT/run\nmkdir -p \"$run_dir\"\ndocker() {{\n  if [ \"$1\" = run ]; then\n    printf '%s\\n' \"$*\" > \"$OUT/docker-run.txt\"\n    [ ! -f '{canned}' ] || cp '{canned}' \"$run_dir/osv-report/advisory.json\"\n    return {status}\n  fi\n}}\nosv_database image\nprintf 'downloaded\\n'\n",
        canned = canned.display(),
    ))
}

#[test]
fn a_database_download_that_misses_the_fixture_advisory_fails_the_gate() {
    let repo = Repo::new();
    let other = FIXTURE_FINDING
        .replace("RUSTSEC-2022-0013", "RUSTSEC-2099-0001")
        .replace("GHSA-m5pq-gvj9-9vr8", "GHSA-0000-0000-0000");
    for (status, report) in [
        (0, Some(FIXTURE_FINDING)),
        (2, Some(FIXTURE_FINDING)),
        (1, Some(other.as_str())),
        (1, Some(&FIXTURE_FINDING.replace("1.5.4", "1.5.5"))),
    ] {
        let output = download_database(&repo, status, report);
        assert_eq!(
            output.status.code(),
            Some(1),
            "{status} {report:?}: {}{}",
            stdout(&output),
            stderr(&output)
        );
        let log = repo.log();
        assert!(log.contains(&format!("GATE FAIL {}", repo.head())), "{log}");
        assert!(!log.contains("GATE PASS"), "{log}");
        assert!(!stdout(&output).contains("downloaded\n"), "{log}");
    }
}

#[test]
fn a_database_report_that_is_not_written_voids_the_gate() {
    let repo = Repo::new();
    let output = download_database(&repo, 1, None);
    voided(&repo, &output, "is not a JSON report written in this run");
    let output = repo.source_gate(
        "stamp=test\nrun_dir=$OUT/run\nmkdir -p \"$run_dir/osv-report\"\ndocker() { [ \"$1\" = volume ]; }\nosv_database image\n",
    );
    voided(&repo, &output, "cannot be written");
}

#[test]
fn a_database_download_that_lists_the_fixture_advisory_passes() {
    let repo = Repo::new();
    let output = download_database(&repo, 1, Some(FIXTURE_FINDING));
    assert!(
        output.status.success(),
        "{}{}",
        stdout(&output),
        stderr(&output)
    );
    assert!(stdout(&output).ends_with("downloaded\n"));
    assert_eq!(
        repo.log(),
        "Linux arm64 osv-scanner database downloaded into the volume pappaya-gate-osv-test\n"
    );
    let run = fs::read_to_string(repo.folder.path("out/docker-run.txt")).expect("the docker run");
    assert!(run.trim_end().ends_with(DATABASE_SCAN), "{run}");
}

#[test]
fn the_linux_steps_run_with_no_network_and_are_told_so() {
    let repo = Repo::new();
    let linux = offline_records("Linux");
    let output = repo.source_gate(&format!(
        "stamp=test\nrun_dir=$OUT/run\npin=1.0.0\nmkdir -p \"$run_dir\" \"$src/ci\"\nprintf 'FROM image\\n' > \"$src/ci/Containerfile\"\nprintf 'sha256:test\\n' > \"$run_dir/image-id\"\ndocker() {{\n  if [ \"$1\" = run ]; then\n    printf '%s\\n' \"$*\" >> \"$OUT/docker-runs.txt\"\n    printf '{SIX_PASSES}{linux}'\n  fi\n}}\nosv_database() {{ :; }}\ncheckout_is_head() {{ :; }}\nlinux_run\nprintf 'ran\\n'\n"
    ));
    assert!(
        stdout(&output).ends_with("ran\n"),
        "{}{}",
        stdout(&output),
        stderr(&output)
    );
    let runs =
        fs::read_to_string(repo.folder.path("out/docker-runs.txt")).expect("the docker runs");
    let steps: Vec<&str> = runs
        .lines()
        .filter(|run| run.ends_with(" ci/container.sh"))
        .collect();
    assert_eq!(steps.len(), 1, "{runs}");
    for wanted in ["--network none", "--env PAPPAYA_NETWORK=none"] {
        assert!(steps[0].contains(wanted), "{wanted}: {}", steps[0]);
    }
}
