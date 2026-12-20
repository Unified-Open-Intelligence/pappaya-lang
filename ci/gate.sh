#!/usr/bin/env bash
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
registry_volume=pappaya-gate-registry
overrides=(PAPPAYA_ONLY_STEPS PAPPAYA_REQUIRED_TESTS PAPPAYA_TEST_ARGS PAPPAYA_STEP_OUTPUT PAPPAYA_OSV_DATABASE)
step_names=("1 fmt" "2 clippy" "3 test" "4 conformance" "5 required-tests" "6 vulnerabilities")
offline_records=("control:" "sum\.pap, cold," "sum\.pap, warm," "e1-glossary-file, cold," "e1-glossary-file, warm,")
head=none
tree=none
log=/dev/null
lock=
src=
mac_target=
target_volume=
osv_volume=

refuse() {
    printf 'gate: refused: %s\n' "$1" >&2
    exit 2
}

log_failed() {
    printf 'gate: the log %s cannot be written, so this run gives no receipt\n' "$log" >&2
    exit 3
}

say() {
    printf '%s\n' "$*" >> "$log" || log_failed
    printf '%s\n' "$*"
}

sha256() {
    if command -v sha256sum > /dev/null; then
        sha256sum -- "$@"
    else
        shasum -a 256 -- "$@"
    fi
}

finish() {
    local verdict=$1 status=$2 line sum
    say "GATE $verdict $head"
    line=$(sha256 "$log") || log_failed
    sum=${line%% *}
    printf 'gate log: %s\nlog sha256: %s\n' "$log" "$sum"
    exit "$status"
}

snapshot() {
    local dir=$1 first second commit_tree status
    first=$(git -C "$dir" rev-parse --verify HEAD) || return 1
    status=$(git -C "$dir" status --porcelain --untracked-files=all) || return 1
    second=$(git -C "$dir" rev-parse --verify HEAD) || return 1
    [ "$first" = "$second" ] || return 1
    commit_tree=$(git -C "$dir" rev-parse --verify "$first^{tree}") || return 1
    printf '%s %s\n%s' "$first" "$commit_tree" "$status"
}

clean_head() {
    local state
    state=$(snapshot "$1") || refuse "the git state of $1 cannot be read, or HEAD moved while it was read"
    [ -z "$(printf '%s' "$state" | sed 1d)" ] || refuse "the tree is not clean (git status --porcelain is not empty)"
    printf '%s' "$state" | sed -n 1p
}

check_out() {
    git clone --quiet --local --no-checkout -- "$repo" "$src" && git -C "$src" checkout --quiet --detach "$head"
}

isolated_checkout() {
    if ! check_out; then
        say "the commit $head could not be checked out into $src"
        finish VOID 3
    fi
    checkout_is_head "the checkout"
    say "checkout $src"
}

checkout_is_head() {
    local state
    if ! state=$(snapshot "$src"); then
        say "the checkout's git state could not be read after $1, or its HEAD moved while it was read"
        finish VOID 3
    fi
    if [ "$state" != "$head $tree" ]; then
        say "the checkout is not the commit $head with a clean tree after $1:"
        say "$state"
        finish VOID 3
    fi
}

summary_lines() {
    local lines status=0
    lines=$(grep -E '^(diagnostic: |step [0-9]|conformance: |required test |vulnerabilities: |offline: |rustc |PASS |FAIL |UNTESTED)' "$1") || status=$?
    if [ "$status" -gt 1 ]; then
        say "the output $1 could not be read"
        return 1
    fi
    [ -z "$lines" ] || say "$lines"
}

count_lines() {
    local status=0
    grep -c "$@" || status=$?
    [ "$status" -le 1 ]
}

recorded_all_steps() {
    local file=$1 step count
    for step in "${step_names[@]}"; do
        count=$(count_lines -xF "step $step: exit 0" "$file") || return 1
        [ "$count" -eq 1 ] || return 1
    done
    count=$(count_lines -E '^diagnostic: ' "$file") || return 1
    [ "$count" -eq 0 ]
}

recorded_offline() {
    local file=$1 system=$2 record count
    for record in "${offline_records[@]}"; do
        count=$(count_lines -E "^offline: $system, [^:]*: $record " "$file") || return 1
        [ "$count" -eq 1 ] || return 1
    done
    count=$(count_lines -E '^offline: ' "$file") || return 1
    [ "$count" -eq "${#offline_records[@]}" ]
}

platform_passed() {
    local platform=$1 status=$2 output=$3
    [ "$status" -eq 0 ] || finish FAIL 1
    if ! recorded_all_steps "$output"; then
        say "$platform did not record each of the ${#step_names[@]} steps passing exactly once"
        finish FAIL 1
    fi
    if ! recorded_offline "$output" "${platform%% *}"; then
        say "$platform did not record the offline control and the offline builds of sum.pap and e1-glossary-file, cold and warm, exactly once each and nothing else offline"
        finish FAIL 1
    fi
}

cleanup() {
    local volume
    [ -z "$src" ] || rm -rf -- "$src"
    [ -z "$mac_target" ] || rm -rf -- "$mac_target"
    for volume in "$target_volume" "$osv_volume"; do
        if [ -n "$volume" ] && ! docker volume rm "$volume" > /dev/null 2>&1; then
            printf 'gate: the volume %s could not be removed\n' "$volume" >&2
        fi
    done
    [ -z "$lock" ] || rmdir -- "$lock"
}

pinned_rustc() {
    sed -n 's/^channel = "\(.*\)"$/\1/p' "$1/rust-toolchain.toml"
}

macos_run() {
    local output=$run_dir/macos.txt status=0
    mac_target=$run_dir/macos-target
    say "macOS arm64: $(sw_vers -productVersion) $(uname -m)"
    say "rustc ${mac_rustc#rustc }"
    PAPPAYA_STEP_OUTPUT=$run_dir/macos-steps CARGO_TARGET_DIR=$mac_target "$src/ci/steps.sh" > "$output" 2>&1 || status=$?
    say "macOS arm64 steps:"
    summary_lines "$output" || finish VOID 3
    say "macOS arm64 exit $status"
    checkout_is_head "the macOS run"
    platform_passed "macOS arm64" "$status" "$output"
}

osv_database() {
    local image=$1 status=0 reports=$run_dir/osv-report report
    report=$reports/advisory.json
    osv_volume=pappaya-gate-osv-$stamp
    docker volume create "$osv_volume" > /dev/null || finish VOID 3
    if ! mkdir "$reports" || ! : > "$report"; then
        say "the report $report cannot be written"
        finish VOID 3
    fi
    docker run --rm --platform linux/arm64 --volume "$src:/work/pappaya:ro" --volume "$osv_volume:/gate/osv" --volume "$reports:/gate/report" \
        --workdir /work/pappaya --env OSV_SCANNER_LOCAL_DB_CACHE_DIRECTORY=/gate/osv "$image" \
        osv-scanner scan source --config ci/osv-scanner.toml --format json --all-packages --output-file /gate/report/advisory.json \
        --offline-vulnerabilities --download-offline-databases --lockfile Cargo.lock:ci/fixtures/advisory.lock \
        > "$run_dir/osv-database.txt" 2>&1 || status=$?
    if [ "$status" -ne 1 ]; then
        say "the osv-scanner database was not downloaded: its scan of ci/fixtures/advisory.lock exited $status, not 1"
        finish FAIL 1
    fi
    if ! jq -e '.results | type == "array"' "$report" > /dev/null 2>&1; then
        say "the osv-scanner report $report is not a JSON report written in this run"
        finish VOID 3
    fi
    if ! jq -e 'any(.results[].packages[]; .package.ecosystem == "crates.io" and .package.name == "regex" and .package.version == "1.5.4"
        and any(.vulnerabilities[]?; .id == "RUSTSEC-2022-0013" or any(.aliases[]?; . == "RUSTSEC-2022-0013")))' "$report" > /dev/null; then
        say "the osv-scanner database was not downloaded: its report on ci/fixtures/advisory.lock does not list regex 1.5.4 with RUSTSEC-2022-0013"
        finish FAIL 1
    fi
    say "Linux arm64 osv-scanner database downloaded into the volume $osv_volume"
}

linux_run() {
    local output=$run_dir/linux.txt status=0 image mounts
    docker build --quiet --platform linux/arm64 --iidfile "$run_dir/image-id" --file "$src/ci/Containerfile" "$src/ci" > /dev/null || finish FAIL 1
    image=$(cat "$run_dir/image-id")
    say "Linux arm64 image $image from $(head -1 "$src/ci/Containerfile" | cut -d' ' -f2)"
    target_volume=pappaya-gate-target-$stamp
    docker volume create "$target_volume" > /dev/null || finish VOID 3
    mkdir "$run_dir/linux-steps"
    mounts=(--volume "$src:/work/pappaya:ro" --volume "$target_volume:/gate/target" --volume "$registry_volume:/usr/local/cargo/registry" --volume "$run_dir/linux-steps:/gate/out")
    docker run --rm --platform linux/arm64 "${mounts[@]}" --workdir /work/pappaya "$image" \
        cargo fetch --locked > /dev/null 2>&1 || finish FAIL 1
    osv_database "$image"
    docker run --rm --platform linux/arm64 --network none "${mounts[@]}" --volume "$osv_volume:/gate/osv:ro" --workdir /work/pappaya \
        --env CARGO_TARGET_DIR=/gate/target --env CARGO_NET_OFFLINE=true --env PAPPAYA_NETWORK=none --env PAPPAYA_STEP_OUTPUT=/gate/out \
        --env PAPPAYA_OSV_DATABASE=/gate/osv --env "PAPPAYA_PINNED_RUSTC=$pin" "$image" ci/container.sh > "$output" 2>&1 || status=$?
    say "Linux arm64 container steps:"
    summary_lines "$output" || finish VOID 3
    say "Linux arm64 exit $status"
    checkout_is_head "the Linux run"
    platform_passed "Linux arm64" "$status" "$output"
}

main() {
    local name start logs files main_commit
    for name in "${overrides[@]}"; do
        [ -z "${!name+set}" ] || refuse "$name is set; the gate always runs all ${#step_names[@]} steps with the checked-in list, so unset it (ci/steps.sh alone takes it)"
    done
    cd "$repo"
    logs=${PAPPAYA_GATE_LOGS:-$repo/target/gate}
    mkdir -p "$logs"
    mkdir "$logs/gate.lock" 2> /dev/null || refuse "another gate run holds $logs/gate.lock; wait for it, or remove the folder if no gate is running"
    lock=$logs/gate.lock
    trap cleanup EXIT
    start=$(clean_head "$repo") || exit "$?"
    head=${start%% *}
    tree=${start#* }
    git fetch --quiet origin main || refuse "cannot fetch origin main"
    main_commit=$(git rev-parse --verify origin/main) || refuse "origin/main cannot be read"
    git merge-base --is-ancestor "$main_commit" "$head" || refuse "HEAD does not contain origin/main $main_commit; update the branch first"
    docker info > /dev/null 2>&1 || refuse "the Docker engine is not running; start OrbStack first"
    [ "$(uname -s) $(uname -m)" = "Darwin arm64" ] || refuse "the gate runs on macOS arm64, not $(uname -s) $(uname -m)"

    stamp=$(date -u +%Y%m%dT%H%M%SZ)-$$
    run_dir=$logs/gate-$stamp
    mkdir "$run_dir"
    log=$run_dir.log
    src=$run_dir/src
    say "gate started $stamp"
    say "head $head"
    say "tree $tree"
    say "origin/main $main_commit"
    isolated_checkout
    pin=$(pinned_rustc "$src")
    if [ -z "$pin" ]; then
        say "rust-toolchain.toml names no channel"
        finish FAIL 1
    fi
    mac_rustc=$(cd "$src" && rustc --version) || finish FAIL 1
    case "$mac_rustc" in
        "rustc $pin "*) ;;
        *)
            say "rustc on macOS is $mac_rustc, not the pinned $pin"
            finish FAIL 1
            ;;
    esac
    files=$(cd "$src" && sha256 ci/gate.sh ci/container.sh ci/steps.sh ci/required-tests.txt ci/Containerfile ci/osv-scanner.txt ci/osv-scanner.sh ci/osv-scanner.toml rust-toolchain.toml Cargo.lock) || finish VOID 3
    say "files:"
    say "$(printf '%s\n' "$files" | sed 's/^/  /')"
    macos_run
    linux_run
    finish PASS 0
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
    main "$@"
fi
