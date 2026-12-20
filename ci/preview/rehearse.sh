#!/usr/bin/env bash
set -euo pipefail
umask 077
export LC_ALL=C
cd "$(dirname "$0")/../.."
repo=$PWD
work=$(mktemp -d "${TMPDIR:-/tmp}/pappaya-preview.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
trap 'exit 1' HUP INT TERM
release="$work/release files"
visitor="$work/empty home"
template=$repo/ci/preview/install.sh
installer=$work/install.sh
trusted=$work/publisher
other=$work/other
prefix=$visitor/.pappaya-preview
live=$prefix/current
cli=$live/bin/pappaya
rustup_home=$(rustup show home)
commit=$(git rev-parse --verify HEAD)
bash ci/preview/package.sh "$release"
cp "$release/manifest" "$work/original"
target=$(sed -n 2p "$work/original")
version=$(sed -n 3p "$work/original")
state=$(sed -n 5p "$work/original")
case $state in
    clean) other_state=modified ;;
    modified) other_state=clean ;;
    *) exit 1 ;;
esac
pin=$(sed -n 6p "$work/original")
[ "$pin" = "$(sed -n 's/^channel = "\(.*\)"$/\1/p' rust-toolchain.toml)" ]
[ "$commit" = "$(sed -n 4p "$work/original")" ]
[ "$version" = "$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)" ]

notices=$release/THIRD-PARTY-NOTICES
cargo tree --offline --locked -p pappaya-cli --edges normal,no-proc-macro --prefix none --target "$target" |
    awk '$1 !~ /^pappaya-/ {print $1, substr($2,2)}' | sort -u > "$work/packages"
awk '/^Package / {print $2, $3}' "$notices" | sort > "$work/reported"
cmp "$work/packages" "$work/reported"
while read -r name number; do
    grep -q "^$name-$number/LICENSE" "$notices"
done < "$work/packages"
grep -q '^clap ' "$work/reported"
grep -q '^unicode-normalization ' "$work/reported"
grep -q '^SPDX-License-Identifier: Unicode-3.0$' "$notices"
grep -q 'THIRD-PARTY-NOTICES' "$release/NOTICE"
printf 'PASS %s, %s locked packages with licences and the Unicode data notice\n' "$target" "$(awk 'END {print NR}' "$work/reported")"

for key in "$trusted" "$other"; do
    /usr/bin/openssl genrsa -out "$key" 3072 2> /dev/null
    /usr/bin/openssl rsa -in "$key" -pubout -out "$key.pem" 2> /dev/null
done
awk -v state="$state" -v key="$trusted.pem" -v commit="$commit" '
    /^trusted_key=/ {
        printf "trusted_key=\047"
        while ((getline line < key) > 0) print line
        print "\047"
        next
    }
    /^trusted_state=/ { print "trusted_state=" state; next }
    /^trusted_commit=/ { print "trusted_commit=\047" commit "\047"; next }
    { print }
' "$template" > "$installer"

sign() {
    /usr/bin/openssl dgst -sha256 -sign "$1" -out "$release/manifest.sig" "$release/manifest"
}

install_preview() {
    env -i HOME="$visitor" PATH=/usr/bin:/bin /bin/bash "$1" "$release"
}

inventory() {
    (
        cd "$visitor"
        case $target in
            aarch64-apple-darwin) stat -f '%d %i %p %l %u %g' . ;;
            aarch64-unknown-linux-gnu) stat -c '%d %i %f %h %u %g' . ;;
            *) exit 1 ;;
        esac
        find . -mindepth 1 -print | sort | while IFS= read -r item; do
            ls -ldin "$item"
            if [ -f "$item" ] && [ ! -L "$item" ]; then
                /usr/bin/openssl dgst -sha256 < "$item"
            fi
        done
    )
}

refusal() {
    inventory > "$work/before"
    if install_preview "${3:-$installer}" > "$work/reason" 2>&1; then
        printf 'Accepted %s.\n' "$1" >&2
        exit 1
    fi
    grep -Fq "$2" "$work/reason" || { cat "$work/reason" >&2; exit 1; }
    inventory > "$work/after"
    cmp "$work/before" "$work/after"
    printf 'PASS refused %s, home unchanged\n' "$1"
}

mkdir "$visitor" "$work/demo" "$work/no-rust"
cp examples/initials.pap "$work/demo/"
cd "$work/demo"
refusal 'a missing signature' 'manifest.sig'
sign "$trusted"
refusal 'an unpinned installer' 'no approved preview key' "$template"
install_preview "$installer" | tee "$work/result"
grep -Fq "rustup toolchain install $pin --profile minimal" "$work/result"
[ ! -e "$visitor/.rustup" ] && [ ! -e "$visitor/.cargo" ]
actual=$("$cli" --version)
[ "$actual" = "pappaya $version" ]
cmp "$live/kit/pappaya/SKILL.md" "$repo/docs/agents/skill/SKILL.md"
cmp "$live/kit/pappaya/llms.txt" "$repo/docs/agents/llms.txt"
for file in LICENSE LICENSE-MIT-0 NOTICE THIRD-PARTY-NOTICES manifest manifest.sig; do
    cmp "$live/$file" "$release/$file"
done
inventory > "$work/before"
install_preview "$installer" > /dev/null
inventory > "$work/after"
cmp "$work/before" "$work/after"
printf 'PASS repeat install, one matching CLI, kit and notices\n'

without_rust() {
    env -i HOME="$visitor" PATH="$work/no-rust" "$cli" "$@"
}

without_rust check initials.pap
without_rust explain initials.pap > "$work/explanation"
grep -Fq 'For each word in the arguments:' "$work/explanation"
actual=$(without_rust run initials.pap Unified Open Intelligence)
[ "$actual" = UOI ]
if without_rust build initials.pap -o initials 2> "$work/no-compiler"; then exit 1; fi
grep -Fq "$pin" "$work/no-compiler"
[ ! -e initials ] && [ ! -e "$visitor/.rustup" ]
printf 'PASS check, explain, run and missing compiler refusal without Rust\n'

mv "$release/bin/pappaya" "$work/working-cli"
printf '%s\n' '#!/bin/sh' "echo pappaya $version" 'exit 1' > "$release/bin/pappaya"
failed_digest=$(/usr/bin/openssl dgst -sha256 < "$release/bin/pappaya" | awk '{print $NF}')
sed "7s/^[0-9a-f]*/$failed_digest/" "$work/original" > "$release/manifest"
sign "$trusted"
refusal 'a CLI that prints the right version but exits 1' 'version check failed'
mv -f "$work/working-cli" "$release/bin/pappaya"
cp "$work/original" "$release/manifest"
sign "$trusted"

printf 'x' >> "$release/manifest.sig"
refusal 'a damaged signature' 'signature size'
cp "$other.pem" "$release/publisher.pem"
sign "$other"
refusal 'another signer even with its key in the release' 'trusted publisher'
sign "$trusted"
printf 'x' >> "$release/manifest"
refusal 'a changed manifest' 'trusted publisher'
sed '2s/.*/wrong-target/' "$work/original" > "$release/manifest"
sign "$trusted"
refusal 'a signed wrong target' 'machine requires'
sed '4s/.*/wrong-commit/' "$work/original" > "$release/manifest"
sign "$trusted"
refusal 'a signed other commit' 'trusted commit'
sed "5s/.*/$other_state/" "$work/original" > "$release/manifest"
sign "$trusted"
touch -t 200001010000 "$visitor"
refusal 'a signed other source state' 'trusted state'
cp "$work/original" "$release/manifest"
tail -1 "$work/original" >> "$release/manifest"
sign "$trusted"
refusal 'a signed duplicate entry' 'signed manifest'
cp "$work/original" "$release/manifest"
sign "$trusted"

for file in bin/pappaya kit/pappaya/SKILL.md kit/pappaya/llms.txt LICENSE LICENSE-MIT-0 NOTICE THIRD-PARTY-NOTICES; do
    cp "$release/$file" "$work/backup"
    printf 'x' >> "$release/$file"
    refusal "a changed $file" 'signed manifest'
    mv "$work/backup" "$release/$file"
done
mv "$release/bin/pappaya" "$work/backup"
refusal 'a missing CLI' 'Missing or unsafe'
ln -s "$work/backup" "$release/bin/pappaya"
refusal 'a linked CLI' 'Missing or unsafe'
mv -f "$work/backup" "$release/bin/pappaya"
mv "$live" "$prefix/previous"
ln -s "$work/demo" "$live"
refusal 'an unexpected current link' 'Unexpected preview link'
unlink "$live"
mv "$prefix/previous" "$live"
prior=$(readlink "$live")
mv "$live/bin/pappaya" "$work/backup"
install_preview "$installer" > /dev/null
[ "$(readlink "$live")" != "$prior" ]
actual=$("$cli" --version)
[ "$actual" = "pappaya $version" ]
printf 'PASS recovered a missing installed CLI\n'

visitor="$work/native home"
mkdir "$visitor"
env -i HOME="$visitor" PATH=/usr/bin:/bin RUSTUP_HOME="$rustup_home" /bin/bash "$installer" "$release" > "$work/result"
if grep -q 'Pinned Rust not found' "$work/result"; then exit 1; fi
cli=$visitor/.pappaya-preview/current/bin/pappaya
env -i HOME="$visitor" PATH=/usr/bin:/bin RUSTUP_HOME="$rustup_home" "$cli" build initials.pap -o initials
actual=$(env -i HOME="$visitor" PATH="$work/no-rust" ./initials Unified Open Intelligence)
[ "$actual" = UOI ]
printf 'PASS built with rustc %s and ran native initials without Rust on %s\n' "$pin" "$target"
