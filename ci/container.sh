#!/usr/bin/env bash
set -euo pipefail

pin=${PAPPAYA_PINNED_RUSTC:?the gate sets PAPPAYA_PINNED_RUSTC to the release rust-toolchain.toml pins}
platform="$(uname -s) $(uname -m)"
if [ "$platform" != "Linux aarch64" ]; then
    printf 'gate: the container is %s, not Linux aarch64\n' "$platform"
    exit 2
fi
version=$(rustc --version)
case "$version" in
    "rustc $pin "*) ;;
    *)
        printf 'gate: rustc in the container is %s, not the pinned %s\n' "$version" "$pin"
        exit 2
        ;;
esac
printf 'rustc %s\n' "${version#rustc }"
exec "$(dirname "${BASH_SOURCE[0]}")/steps.sh"
