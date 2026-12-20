mod common;
mod executable;
mod root;

use common::{Scratch, text};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const RECORDED: &str = "ci/fixtures/freshness/recorded";
const CURL: &str = r#"#!/bin/sh
for word in "$@"; do
    url=$word
done
case $url in
    https://index.crates.io/*) file=$RECORDED/index/${url#https://index.crates.io/} ;;
    https://static.rust-lang.org/dist/*) file=$RECORDED/${url#https://static.rust-lang.org/dist/} ;;
    *) file= ;;
esac
if [ -z "$file" ] || [ ! -f "$file" ]; then
    echo "curl: (22) The requested URL returned error: 404" >&2
    exit 22
fi
cat "$file"
"#;
const GH: &str = r#"#!/bin/sh
file=$RECORDED/$(printf '%s' "$2" | tr / .).json
if [ "$1" != api ] || [ "$3" != --jq ] || [ ! -f "$file" ]; then
    echo "gh: Not Found (HTTP 404)" >&2
    exit 1
fi
jq -r "$4" "$file"
"#;
const FALLBACK_FAILS: &str = r#"#!/bin/sh
for word in "$@"; do
    if [ "$word" = 0.4.2 ]; then
        echo '    Updating `recorded` index' >&2
        echo 'error: failed to query replaced source registry `crates-io`' >&2
        echo '' >&2
        echo 'Caused by:' >&2
        echo '  the index is out of reach' >&2
        exit 101
    fi
done
exec "$REAL_CARGO" "$@"
"#;
const BEHIND_REPORT: &str = "behind: toolchain 1.100.0 in rust-toolchain.toml, newest stable 1.100.1\nfreshness: 1 behind\n";
const CLEAN_REPORT: &str =
    "checked: rust-toolchain.toml: toolchain 1.100.1\nfreshness: nothing behind\n";
const BLOCKED: &str = "\
checked: ci/fixtures/freshness/blocked/Cargo.lock: 1 crate from crates.io, 1 other package
resolver-blocked: crate hex 0.4.2 in ci/fixtures/freshness/blocked/Cargo.lock, newest stable 0.4.3, newest resolvable 0.4.2
resolver-blocked: blocking requirement: freshness-blocked v0.1.0 requires hex = \"<0.4.3\"
resolver-blocked: resolver error: error: failed to select a version for the requirement `hex = \"<0.4.3\"`
resolver-blocked: resolver error: candidate versions found which didn't match: 0.4.3
resolver-blocked: resolver error: location searched: `ci/fixtures/freshness/recorded` index (which is replacing registry `crates-io`)
resolver-blocked: resolver error: required by package `freshness-blocked v0.1.0 (ci/fixtures/freshness/blocked)`
resolver-blocked: resolver error: note: perhaps a crate was updated and forgotten to be re-vendored?
";
const EXCEPTION: &str = "freshness-blocked v0.1.0 requires hex = \"<0.4.3\", recorded at https://example.invalid/freshness/hex";

struct Run {
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

fn checkout() -> PathBuf {
    fs::canonicalize(root::repo_root()).expect("the repository's root")
}

fn path_with(bin: &Path) -> String {
    format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    )
}

fn freshness(args: &[&str]) -> Run {
    freshness_with(args, None)
}

fn freshness_with(args: &[&str], cargo: Option<&str>) -> Run {
    let scratch = Scratch::new();
    let bin = scratch.dir().join("bin");
    executable::write(&bin.join("curl"), CURL);
    executable::write(&bin.join("gh"), GH);
    if let Some(script) = cargo {
        executable::write(&bin.join("cargo"), script);
    }
    let recorded = checkout().join(RECORDED);
    let config = scratch.file(
        "cargo-home/config.toml",
        &format!(
            "[source.crates-io]\nreplace-with = \"recorded\"\n\n[source.recorded]\nlocal-registry = \"{}\"\n",
            recorded.display()
        ),
    );
    let output = without_cargo_settings(&mut Command::new("bash"))
        .arg(checkout().join("ci/freshness.sh"))
        .args(args)
        .env("PATH", path_with(&bin))
        .env("RECORDED", &recorded)
        .env("REAL_CARGO", env!("CARGO"))
        .env("CARGO_HOME", config.parent().expect("the Cargo home"))
        .output()
        .expect("bash runs ci/freshness.sh");
    Run {
        status: output.status.code(),
        stdout: text(&output.stdout),
        stderr: text(&output.stderr),
    }
}

fn without_cargo_settings(command: &mut Command) -> &mut Command {
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("CARGO_") {
            command.env_remove(name);
        }
    }
    command
}

fn assert_run(run: &Run, status: i32, stdout: &str, stderr: &str) {
    assert_eq!(run.stdout, stdout);
    assert_eq!(run.stderr, stderr);
    assert_eq!(run.status, Some(status));
}

fn checked(fixture: &str) -> String {
    format!(
        "checked: ci/fixtures/freshness/{fixture}/Cargo.lock: 1 crate from crates.io, 1 other package\n"
    )
}

#[test]
fn a_crate_held_one_release_back_is_behind() {
    assert_run(
        &freshness(&["lockfile", "ci/fixtures/freshness/behind/Cargo.lock"]),
        1,
        &format!(
            "{}behind: crate hex 0.4.2 in ci/fixtures/freshness/behind/Cargo.lock, newest stable 0.4.3\nfreshness: 1 behind\n",
            checked("behind")
        ),
        "",
    );
}

#[test]
fn a_yanked_pin_newer_than_every_release_reports_the_stable_target() {
    assert_run(
        &freshness(&["lockfile", "ci/fixtures/freshness/yanked-pin/Cargo.lock"]),
        1,
        &format!(
            "{}behind: crate hex 0.6.0 in ci/fixtures/freshness/yanked-pin/Cargo.lock, yanked, newest stable 0.4.3\nfreshness: 1 behind\n",
            checked("yanked-pin")
        ),
        "",
    );
}

#[test]
fn a_pre_release_pin_ahead_of_the_stable_line_reports_the_stable_target() {
    assert_run(
        &freshness(&[
            "lockfile",
            "ci/fixtures/freshness/pre-release-pin/Cargo.lock",
        ]),
        1,
        &format!(
            "{}behind: crate hex 0.5.0-alpha.1 in ci/fixtures/freshness/pre-release-pin/Cargo.lock, a pre-release, newest stable 0.4.3\nfreshness: 1 behind\n",
            checked("pre-release-pin")
        ),
        "",
    );
}

#[test]
fn an_empty_index_response_is_refused() {
    assert_run(
        &freshness(&["lockfile", "ci/fixtures/freshness/empty-index/Cargo.lock"]),
        2,
        &checked("empty-index"),
        "freshness: refused: the crates.io index lists no release of hey\n",
    );
}

#[test]
fn a_toolchain_on_the_stable_release_before_the_newest_is_behind() {
    assert_run(
        &freshness(&["toolchain", "ci/fixtures/freshness/old-toolchain.toml"]),
        1,
        "\
checked: ci/fixtures/freshness/old-toolchain.toml: toolchain 1.100.0
behind: toolchain 1.100.0 in ci/fixtures/freshness/old-toolchain.toml, newest stable 1.100.1
freshness: 1 behind
",
        "",
    );
}

#[test]
fn an_action_on_an_older_release_tag_is_behind() {
    assert_run(
        &freshness(&["workflow", "ci/fixtures/freshness/old-action.yml"]),
        1,
        "\
checked: ci/fixtures/freshness/old-action.yml: 1 action
behind: action actions/checkout@v7.0.0 in ci/fixtures/freshness/old-action.yml, newest release v7.0.1 at 3d3c42e5aac5ba805825da76410c181273ba90b1
freshness: 1 behind
",
        "",
    );
}

#[test]
fn every_form_that_hides_an_action_is_refused() {
    assert_run(
        &freshness(&["workflow", "ci/fixtures/freshness/hidden-actions.yaml"]),
        2,
        "",
        "\
freshness: refused: ci/fixtures/freshness/hidden-actions.yaml: write each action on a line of its own as uses: OWNER/REPOSITORY@REF, unquoted and outside a flow mapping:
freshness: refused: ci/fixtures/freshness/hidden-actions.yaml:11:       - { uses: actions/checkout@v7.0.0 }
freshness: refused: ci/fixtures/freshness/hidden-actions.yaml:15:       - \"uses\": actions/checkout@v7.0.0
",
    );
}

#[test]
fn a_resolver_blocked_release_is_listed_with_its_requirement_and_fails() {
    assert_run(
        &freshness(&["lockfile", "ci/fixtures/freshness/blocked/Cargo.lock"]),
        1,
        &format!("{BLOCKED}freshness: 1 behind\n"),
        "",
    );
}

#[test]
fn an_exception_naming_the_crate_the_version_and_the_requirement_passes() {
    assert_run(
        &freshness(&[
            "lockfile",
            "ci/fixtures/freshness/blocked/Cargo.lock",
            "exceptions",
            "ci/fixtures/freshness/exceptions.toml",
        ]),
        0,
        &format!(
            "{BLOCKED}excepted: crate hex 0.4.3, blocked by {EXCEPTION}\nfreshness: nothing behind\n"
        ),
        "",
    );
}

#[test]
fn a_changed_blocking_requirement_lapses_the_exception() {
    assert_run(
        &freshness(&[
            "lockfile",
            "ci/fixtures/freshness/blocked-changed/Cargo.lock",
            "exceptions",
            "ci/fixtures/freshness/exceptions.toml",
        ]),
        1,
        &format!(
            "{}lapsed exception: crate hex 0.4.3, blocked by {EXCEPTION}\nfreshness: 1 behind\n",
            BLOCKED
                .replace("blocked/", "blocked-changed/")
                .replace("blocked)", "blocked-changed)")
                .replace("\"<0.4.3\"", "\"<=0.4.2\"")
        ),
        "",
    );
}

#[test]
fn an_exception_is_not_applied_while_a_newer_release_resolves() {
    assert_run(
        &freshness(&[
            "lockfile",
            "ci/fixtures/freshness/blocked-older/Cargo.lock",
            "exceptions",
            "ci/fixtures/freshness/exceptions.toml",
        ]),
        1,
        &format!(
            "{}exception not applied: crate hex 0.4.3, blocked by {EXCEPTION}: the lockfile holds 0.4.0, not 0.4.2, the newest release Cargo takes\nfreshness: 1 behind\n",
            BLOCKED
                .replace("blocked/", "blocked-older/")
                .replace("blocked)", "blocked-older)")
                .replace("crate hex 0.4.2", "crate hex 0.4.0")
        ),
        "",
    );
}

#[test]
fn a_conflict_diagnostic_is_read_for_its_requirement_and_reason() {
    assert_run(
        &freshness(&["lockfile", "ci/fixtures/freshness/feature-blocked/Cargo.lock"]),
        1,
        &format!(
            "{}{}",
            checked("feature-blocked"),
            "\
resolver-blocked: crate hex 0.4.0 in ci/fixtures/freshness/feature-blocked/Cargo.lock, newest stable 0.4.3, newest resolvable 0.4.0
resolver-blocked: blocking requirement: freshness-feature v0.1.0 requires hex = \"^0.4\": package `freshness-feature` depends on `hex` with feature `benchmarks` but `hex` does not have that feature.
resolver-blocked: resolver error: error: failed to select a version for `hex`.
resolver-blocked: resolver error:     ... required by package `freshness-feature v0.1.0 (ci/fixtures/freshness/feature-blocked)`
resolver-blocked: resolver error: versions that meet the requirements `^0.4` are: 0.4.3
resolver-blocked: resolver error:
resolver-blocked: resolver error: package `freshness-feature` depends on `hex` with feature `benchmarks` but `hex` does not have that feature.
resolver-blocked: resolver error: help: available features: alloc, default, serde, std
resolver-blocked: resolver error:
resolver-blocked: resolver error:
resolver-blocked: resolver error: failed to select a version for `hex` which could resolve this conflict
freshness: 1 behind
"
        ),
        "",
    );
}

#[test]
fn a_failure_outside_the_resolver_in_a_fallback_probe_is_refused() {
    assert_run(
        &freshness_with(
            &["lockfile", "ci/fixtures/freshness/blocked-older/Cargo.lock"],
            Some(FALLBACK_FAILS),
        ),
        2,
        &checked("blocked-older"),
        "\
freshness: refused: cargo update --precise 0.4.2 failed on hex@0.4.0 in ci/fixtures/freshness/blocked-older/Cargo.lock, and not in its resolver:
freshness: refused: cargo:     Updating `recorded` index
freshness: refused: cargo: error: failed to query replaced source registry `crates-io`
freshness: refused: cargo:
freshness: refused: cargo: Caused by:
freshness: refused: cargo:   the index is out of reach
",
    );
}

fn summary(status: i32, report: &str) -> Run {
    let scratch = Scratch::new();
    let output = Command::new("bash")
        .arg(checkout().join("ci/freshness-report.sh"))
        .arg(status.to_string())
        .arg(scratch.file("report.txt", report))
        .output()
        .expect("bash runs ci/freshness-report.sh");
    Run {
        status: output.status.code(),
        stdout: text(&output.stdout),
        stderr: text(&output.stderr),
    }
}

#[test]
fn the_summary_keeps_the_check_status_and_only_the_validated_last_line() {
    assert_run(
        &summary(0, CLEAN_REPORT),
        0,
        "freshness: nothing behind\n",
        "",
    );
    assert_run(&summary(1, BEHIND_REPORT), 1, "freshness: 1 behind\n", "");
    assert_run(
        &summary(2, CLEAN_REPORT),
        2,
        "Freshness check exited 2. See the run log.\n",
        "",
    );
}

#[test]
fn a_missing_or_mismatched_summary_cannot_pass() {
    let message = "Incomplete freshness report. See the run log.\n";
    assert_run(&summary(0, ""), 2, message, "");
    assert_run(&summary(0, BEHIND_REPORT), 2, message, "");
    assert_run(&summary(1, CLEAN_REPORT), 1, message, "");
    assert_run(&summary(1, "freshness: 0 behind\n"), 1, message, "");
    assert_run(&summary(1, "behind: toolchain\n"), 1, message, "");
}
