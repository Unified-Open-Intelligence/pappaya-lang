#!/usr/bin/env bash
set -euo pipefail
umask 077
export LC_ALL=C CARGO_NET_OFFLINE=true
[ "$#" -eq 1 ] || { printf 'Give a new output folder.\n' >&2; exit 1; }
output=$1
[[ $output == /* ]] || output=$PWD/$output
[ ! -e "$output" ] && [ ! -L "$output" ] || { printf 'Output already exists.\n' >&2; exit 1; }
cd "$(dirname "$0")/../.."

pin=$(sed -n 's/^channel = "\(.*\)"$/\1/p' rust-toolchain.toml)
[[ $pin =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
host=$(rustup run "$pin" rustc -Vv)
target=$(printf '%s\n' "$host" | sed -n 's/^host: //p')
[[ $host == "rustc $pin "* ]] || { printf 'Expected rustc %s.\n' "$pin" >&2; exit 1; }
case "$(uname -s) $(uname -m) $target" in
    'Darwin arm64 aarch64-apple-darwin'|'Linux aarch64 aarch64-unknown-linux-gnu') ;;
    *) printf 'Build on macOS arm64 or GNU/Linux arm64 with the native toolchain.\n' >&2; exit 1 ;;
esac
export RUSTUP_TOOLCHAIN=$pin
commit=$(git rev-parse --verify HEAD)
changes=$(git status --porcelain)
state=clean
[ -z "$changes" ] || state=modified
dest=${CARGO_TARGET_DIR:-target}

kit_checks=(
    llms_txt_is_what_its_sources_and_the_built_command_give
    the_sources_are_the_spec_the_english_chapters_and_one_refusal_per_code
    the_skill_indexes_the_reference_outside_program_blocks
)
results=$(cargo test --locked --offline -p pappaya-cli --test agent_kit \
    -- --exact --format pretty --color never "${kit_checks[@]}") || {
    printf '%s\n' "$results" >&2
    exit 1
}
printf '%s\n' "$results"
for check in "${kit_checks[@]}"; do
    if ! count=$(grep -Fxc "test $check ... ok" <<< "$results") || [ "$count" != 1 ]; then
        printf 'Expected one passing kit check named %s.\n' "$check" >&2
        exit 1
    fi
done
cargo build --release --locked --offline --target "$target" --target-dir "$dest" -p pappaya-cli --bin pappaya

work=$(mktemp -d "$output.build.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
trap 'exit 1' HUP INT TERM
mkdir -p "$work/bin" "$work/kit/pappaya"
cp "$dest/$target/release/pappaya" "$work/bin/"
cp docs/agents/skill/SKILL.md docs/agents/llms.txt "$work/kit/pappaya/"
cp LICENSE LICENSE-MIT-0 NOTICE "$work/"
bash ci/preview/notices.sh "$target" > "$work/THIRD-PARTY-NOTICES"
version=$("$work/bin/pappaya" --version)
[[ $version =~ ^pappaya\ [0-9]+\.[0-9]+\.[0-9]+$ ]]
printf '%s\n' pappaya-preview-v1 "$target" "${version#pappaya }" "$commit" "$state" "$pin" > "$work/manifest"
for file in bin/pappaya kit/pappaya/SKILL.md kit/pappaya/llms.txt LICENSE LICENSE-MIT-0 NOTICE THIRD-PARTY-NOTICES; do
    digest=$(/usr/bin/openssl dgst -sha256 < "$work/$file" | awk '{print $NF}')
    [[ $digest =~ ^[0-9a-f]{64}$ ]]
    printf '%s  %s\n' "$digest" "$file" >> "$work/manifest"
done
mv "$work" "$output"
printf 'Unsigned %s for %s at %s (%s, %s)\n' "$version" "$target" "$output" "$commit" "$state"
