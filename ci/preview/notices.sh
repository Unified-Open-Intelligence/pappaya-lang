#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")/../.."
target=${1:?give the CLI target}
cache=${CARGO_HOME:-$HOME/.cargo}/registry/cache

checksum() {
    awk -v name="$1" -v version="$2" '
        /^\[\[package\]\]/ { named = versioned = registry = 0 }
        $1 == "name" { named = $3 == "\"" name "\"" }
        $1 == "version" { versioned = $3 == "\"" version "\"" }
        $1 == "source" { registry = $3 == "\"registry+https://github.com/rust-lang/crates.io-index\"" }
        named && versioned && registry && $1 == "checksum" { print substr($3, 2, 64) }
    ' Cargo.lock
}

package_notice() {
    local name=$1 version=$2 licence=$3 expected actual archive entry list
    local archives=("$cache"/index.crates.io-*/"$name-$version.crate")
    [ "${#archives[@]}" -eq 1 ] && [ -f "${archives[0]}" ] || {
        printf 'Need one cached crates.io archive for %s %s.\n' "$name" "$version" >&2
        exit 1
    }
    archive=${archives[0]}
    expected=$(checksum "$name" "$version")
    actual=$(/usr/bin/openssl dgst -sha256 < "$archive" | awk '{print $NF}')
    [[ $expected =~ ^[0-9a-f]{64}$ && $actual == "$expected" ]] || {
        printf 'Archive does not match Cargo.lock for %s %s.\n' "$name" "$version" >&2
        exit 1
    }
    list=$(tar -tf "$archive" | awk -F / 'NF == 2 && toupper($2) ~ /^(LICEN[CS]E|COPYRIGHT|NOTICE|COPYING|UNLICENSE)/' | sort)
    [[ -n $licence && $list == */LICENSE* ]] || {
        printf 'Missing licence for %s %s.\n' "$name" "$version" >&2
        exit 1
    }
    printf '\nPackage %s %s\n%s\n' "$name" "$version" "$licence"
    while IFS= read -r entry; do
        printf '\n%s\n\n' "$entry"
        tar -xOf "$archive" "$entry"
        printf '\n'
    done <<< "$list"
}

packages=$(cargo tree --locked --offline --target "$target" -p pappaya-cli --edges normal,no-proc-macro \
    --prefix none --format '{p}|{l}' | sed 's/ (\*)$//' | sort -u)
printf 'Pappaya third-party notices for %s\n' "$target"
printf 'Normal Cargo dependencies of the CLI, excluding proc macros.\n'
while IFS='|' read -r package licence; do
    case "$package" in
        pappaya-*' ('*')') continue ;;
    esac
    package_notice "${package%% *}" "${package#* v}" "$licence"
done <<< "$packages"

unicode=$(sed -n '/^## Unicode data$/,$p' crates/pappaya-english/src/README.md)
[[ $unicode == *'UNICODE LICENSE V3'*'SPDX-License-Identifier: Unicode-3.0'* ]]
printf '\n%s\n' "$unicode"
