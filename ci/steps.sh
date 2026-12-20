#!/usr/bin/env bash
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
out=${PAPPAYA_STEP_OUTPUT:-$repo/target/ci}
required=${PAPPAYA_REQUIRED_TESTS:-$repo/ci/required-tests.txt}
osv_pins=ci/osv-scanner.txt
osv_config=ci/osv-scanner.toml
advisory_fixture=ci/fixtures/advisory.lock
advisory=RUSTSEC-2022-0013
advisory_package=regex
advisory_version=1.5.4
refused=2
fixture_missed=3
scan_failed=4
packages_missed=5
not_clean=6
report_unusable=7
scanner_status=0
mkdir -p "$out"
cd "$repo"

read -r -a test_extra <<< "${PAPPAYA_TEST_ARGS:-}"

report() {
    printf 'step %s %s: exit %s\n' "$1" "$2" "$3"
}

run_step() {
    local number=$1 name=$2 status=0
    shift 2
    printf '::group::step %s %s\n' "$number" "$name"
    "$@" || status=$?
    printf '::endgroup::\n'
    report "$number" "$name" "$status"
    return "$status"
}

formatting() {
    cargo fmt --all --check
}

clippy() {
    cargo clippy --workspace --all-targets --locked -- -D warnings
}

tests() {
    local manifest
    cargo test --workspace --locked --release --no-fail-fast -- ${test_extra[@]+"${test_extra[@]}"} 2>&1 | tee "$out/tests.txt" || return 1
    cargo run --locked --release -p pappaya-cli --example private_packages > "$out/private-packages" || return 1
    while IFS= read -r -d '' manifest; do
        cargo test --manifest-path "$manifest" --target-dir "${CARGO_TARGET_DIR:-$repo/target}/private-suite" --locked --release --no-fail-fast </dev/null 2>&1 | tee -a "$out/tests.txt" || return 1
    done < "$out/private-packages"
}

expect_count() {
    local listed
    listed=$(find conformance -name '*.expect' -type f -print0 | tr -cd '\0' | wc -c) || return 1
    printf '%s' "$listed" | tr -d ' '
}

conformance() {
    local expected passed statuses report=$out/conformance.txt
    if ! expected=$(expect_count) || [ -z "$expected" ] || [ "$expected" -eq 0 ]; then
        printf 'conformance: the .expect files could not be counted\n'
        return 1
    fi
    if cargo run --locked --release -p pappaya-cli -- conformance conformance 2>&1 | tee "$report"; then
        statuses=(0 0)
    else
        statuses=("${PIPESTATUS[@]}")
    fi
    [ "${statuses[0]}" -eq 0 ] || { printf 'conformance: the run exited %s\n' "${statuses[0]}"; return 1; }
    [ "${statuses[1]}" -eq 0 ] || { printf 'conformance: its output could not be written\n'; return 1; }
    passed=$(grep -E '^PASS [0-9]+$' "$report" | awk '{print $2}') || { printf 'conformance: the report has no PASS line\n'; return 1; }
    printf 'conformance: PASS %s of %s .expect files\n' "$passed" "$expected"
    [ "$(printf '%s\n' "$passed" | grep -c .)" -eq 1 ] || { printf 'conformance: expected one PASS line\n'; return 1; }
    [ "$passed" = "$expected" ] || { printf 'conformance: PASS %s is not the %s .expect files\n' "$passed" "$expected"; return 1; }
    for line in 'FAIL 0' 'UNTESTED: none' 'UNTESTED CODES: none'; do
        grep -qxF "$line" "$report" || { printf 'conformance: no line %s\n' "$line"; return 1; }
    done
}

count_lines() {
    local status=0
    grep -c "$@" || status=$?
    [ "$status" -le 1 ]
}

required_tests() {
    local missing=0 names=0 name results passed
    if [ ! -r "$required" ] || [ ! -s "$required" ]; then
        printf 'required tests: %s is missing, unreadable or empty\n' "$required"
        return 1
    fi
    while IFS= read -r name || [ -n "$name" ]; do
        [ -n "$name" ] || continue
        names=$((names + 1))
        results=$(count_lines -E "^test $(printf '%s' "$name" | sed 's/[][\.*^$+?(){}|/]/\\&/g') \.\.\. " "$out/tests.txt") || return 1
        passed=$(count_lines -xF "test $name ... ok" "$out/tests.txt") || return 1
        printf 'required test %s: passed %s time(s), %s result(s)\n' "$name" "$passed" "$results"
        [ "$results" -eq 1 ] && [ "$passed" -eq 1 ] || missing=1
    done < "$required"
    [ "$names" -gt 0 ] || { printf 'required tests: %s names no test\n' "$required"; return 1; }
    return "$missing"
}

osv_scan() {
    local options=(scan source --config "$osv_config" --format json --all-packages --output-file "$2")
    if [ -n "${PAPPAYA_OSV_DATABASE:-}" ]; then
        OSV_SCANNER_LOCAL_DB_CACHE_DIRECTORY=$PAPPAYA_OSV_DATABASE osv-scanner "${options[@]}" --offline-vulnerabilities --lockfile "Cargo.lock:$1"
    else
        osv-scanner "${options[@]}" --lockfile "Cargo.lock:$1"
    fi
}

scan() {
    scanner_status=0
    if ! rm -f -- "$2" || ! : > "$2"; then
        printf 'vulnerabilities: the report %s cannot be written\n' "$2"
        return 1
    fi
    osv_scan "$1" "$2" || scanner_status=$?
}

readable_report() {
    jq -e '.results | type == "array"' "$1" > /dev/null 2>&1 && return 0
    printf 'vulnerabilities: %s is not a JSON report osv-scanner wrote in this run\n' "$1"
    return 1
}

lists_the_advisory() {
    jq -e --arg name "$advisory_package" --arg version "$advisory_version" --arg id "$advisory" \
        'any(.results[].packages[]; .package.ecosystem == "crates.io" and .package.name == $name and .package.version == $version
            and any(.vulnerabilities[]?; .id == $id or any(.aliases[]?; . == $id)))' "$1" > /dev/null
}

pinned_osv_scanner() {
    local pinned found
    pinned=$(sed -n 1p "$osv_pins")
    [ -n "$pinned" ] || { printf 'vulnerabilities: %s names no osv-scanner release on its first line\n' "$osv_pins"; return 1; }
    found=$(osv-scanner --version 2> /dev/null | sed -n 's/^osv-scanner version: //p') || found=
    if [ "$found" != "$pinned" ]; then
        printf 'vulnerabilities: refused: osv-scanner %s is pinned in %s, but %s was found; install that release (on Linux, ci/osv-scanner.sh FOLDER does)\n' \
            "$pinned" "$osv_pins" "${found:-no osv-scanner}"
        return 1
    fi
    command -v jq > /dev/null || { printf 'vulnerabilities: refused: jq, which reads the JSON reports, is not on PATH\n'; return 1; }
    printf 'vulnerabilities: osv-scanner %s, the pinned release\n' "$found"
}

fixture_fails() {
    local report=$out/advisory.json
    scan "$advisory_fixture" "$report" || return "$report_unusable"
    if [ "$scanner_status" -ne 1 ]; then
        printf 'vulnerabilities: osv-scanner exited %s on %s, which must exit 1; a scan that misses a known advisory cannot be trusted\n' "$scanner_status" "$advisory_fixture"
        return "$fixture_missed"
    fi
    readable_report "$report" || return "$report_unusable"
    if ! lists_the_advisory "$report"; then
        printf 'vulnerabilities: %s does not list %s %s with %s\n' "$report" "$advisory_package" "$advisory_version" "$advisory"
        return "$fixture_missed"
    fi
    printf 'vulnerabilities: %s fails with %s, as it must\n' "$advisory_fixture" "$advisory"
}

lockfile_is_clean() {
    local report=$out/vulnerabilities.json packages scanned found
    packages=$(grep -c '^\[\[package\]\]$' Cargo.lock) || { printf 'vulnerabilities: Cargo.lock holds no package\n'; return "$packages_missed"; }
    scan Cargo.lock "$report" || return "$report_unusable"
    case "$scanner_status" in
        0 | 1) ;;
        *)
            printf 'vulnerabilities: osv-scanner exited %s on Cargo.lock\n' "$scanner_status"
            return "$scan_failed"
            ;;
    esac
    readable_report "$report" || return "$report_unusable"
    scanned=$(jq '[.results[].packages[]] | length' "$report") || return "$report_unusable"
    if [ "$scanned" != "$packages" ]; then
        printf 'vulnerabilities: osv-scanner scanned %s of the %s packages in Cargo.lock\n' "$scanned" "$packages"
        return "$packages_missed"
    fi
    found=$(jq -r '.results[].packages[] | select(.vulnerabilities // [] | length > 0) | "\(.package.name) \(.package.version): \([.vulnerabilities[].id] | join(" "))"' "$report") \
        || return "$report_unusable"
    if [ "$scanner_status" -ne 0 ] || [ -n "$found" ]; then
        printf 'vulnerabilities: osv-scanner exited %s on Cargo.lock\n' "$scanner_status"
        [ -z "$found" ] || printf '%s\n' "$found" | sed 's/^/vulnerabilities: Cargo.lock: /'
        return "$not_clean"
    fi
    printf 'vulnerabilities: Cargo.lock, %s packages, no advisory\n' "$packages"
}

vulnerabilities() {
    pinned_osv_scanner || return "$refused"
    [ -z "${PAPPAYA_OSV_DATABASE:-}" ] || printf 'vulnerabilities: offline, with the database in %s\n' "$PAPPAYA_OSV_DATABASE"
    fixture_fails || return "$?"
    lockfile_is_clean
}

steps=("1 fmt formatting" "2 clippy clippy" "3 test tests" "4 conformance conformance" "5 required-tests required_tests" "6 vulnerabilities vulnerabilities")
numbers=()
for step in "${steps[@]}"; do
    numbers+=("${step%% *}")
done
span="${numbers[0]} to ${numbers[${#numbers[@]} - 1]}"
selected=("${numbers[@]}")
if [ -n "${PAPPAYA_ONLY_STEPS+set}" ]; then
    read -r -a selected <<< "$PAPPAYA_ONLY_STEPS"
    if [ "${#selected[@]}" -eq 0 ]; then
        printf 'steps: PAPPAYA_ONLY_STEPS is set but names no step; the steps are %s\n' "$span" >&2
        exit 2
    fi
    for number in "${selected[@]}"; do
        if [[ " ${numbers[*]} " != *" $number "* ]]; then
            printf 'steps: PAPPAYA_ONLY_STEPS names %s; the steps are %s\n' "$number" "$span" >&2
            exit 2
        fi
    done
fi
for name in PAPPAYA_ONLY_STEPS PAPPAYA_REQUIRED_TESTS PAPPAYA_TEST_ARGS; do
    [ -z "${!name+set}" ] || printf 'diagnostic: %s=%s\n' "$name" "${!name}"
done
failed=0
for step in "${steps[@]}"; do
    read -r number name function <<< "$step"
    if [[ " ${selected[*]} " != *" $number "* ]]; then
        continue
    elif [ "$failed" -ne 0 ]; then
        report "$number" "$name" "not run"
    elif ! run_step "$number" "$name" "$function"; then
        failed=1
    fi
done
exit "$failed"
