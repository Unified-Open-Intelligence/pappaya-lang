#!/usr/bin/env bash
set -euo pipefail

pins=$(dirname "${BASH_SOURCE[0]}")/osv-scanner.txt
folder=${1:?usage: ci/osv-scanner.sh FOLDER, the folder to install the pinned osv-scanner into}

refuse() {
    printf 'osv-scanner: %s\n' "$1" >&2
    exit 2
}

case "$(uname -s) $(uname -m)" in
    "Linux x86_64") asset=osv-scanner_linux_amd64 ;;
    "Linux aarch64") asset=osv-scanner_linux_arm64 ;;
    *) refuse "no release is pinned for $(uname -s) $(uname -m); on macOS install osv-scanner $(sed -n 1p "$pins") yourself" ;;
esac
version=$(sed -n 1p "$pins")
sum=$(awk -v name="$asset" '$2 == name { print $1 }' "$pins")
[ -n "$version" ] || refuse "$pins names no version on its first line"
[ "${#sum}" -eq 64 ] || refuse "$pins holds no SHA-256 for $asset"
download=$(mktemp)
trap 'rm -f -- "$download"' EXIT
curl --fail --silent --show-error --location --proto '=https' --tlsv1.2 --retry 5 \
    --output "$download" "https://github.com/google/osv-scanner/releases/download/v$version/$asset"
printf '%s  %s\n' "$sum" "$download" | sha256sum --check --strict --quiet \
    || refuse "$asset of v$version does not have the SHA-256 $pins records"
mkdir -p "$folder"
install -m 0755 "$download" "$folder/osv-scanner"
"$folder/osv-scanner" --version
