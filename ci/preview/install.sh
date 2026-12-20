#!/usr/bin/env bash
set -euo pipefail
umask 077
export PATH=/usr/bin:/bin LC_ALL=C OPENSSL_CONF=/dev/null

trusted_key=''
trusted_commit=''
trusted_state=clean

refuse() {
    printf 'Preview installation refused. %s\n' "$1" >&2
    exit 1
}

[ "$#" -eq 1 ] || refuse 'Give one local release folder.'
[ -n "$trusted_key" ] && [ -n "$trusted_commit" ] || refuse 'This checkout has no approved preview key and commit.'
[ -x /usr/bin/openssl ] || refuse 'This installer needs /usr/bin/openssl.'
case "$(uname -s) $(uname -m)" in
    'Darwin arm64') target=aarch64-apple-darwin ;;
    'Linux aarch64')
        [[ $(getconf GNU_LIBC_VERSION) == 'glibc '* ]] || refuse 'GNU libc is required.'
        target=aarch64-unknown-linux-gnu ;;
    *) refuse 'Use macOS arm64 or GNU/Linux arm64.' ;;
esac

[[ ${HOME:-} == /* && $HOME != / && -d $HOME && -O $HOME ]] || refuse 'Use your own home folder.'
release=$1
while [[ $release == */ && $release != / ]]; do release=${release%/}; done
[ -d "$release" ] && [ ! -L "$release" ] || refuse 'Use a real release folder.'
prefix=$HOME/.pappaya-preview
current=$prefix/current
work=$(mktemp -d "$HOME/.pappaya-verify.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
trap 'exit 1' HUP INT TERM
bundle=$work/bundle
mkdir "$bundle"

stage() {
    local name=$1
    [ -f "$release/$name" ] && [ ! -L "$release/$name" ] && [ -s "$release/$name" ] ||
        refuse "Missing or unsafe file $name."
    cat < "$release/$name" > "$bundle/$name"
}

stage manifest
stage manifest.sig
printf '%s\n' "$trusted_key" > "$work/publisher.pem"
[ "$(wc -c < "$bundle/manifest.sig")" -eq 384 ] || refuse 'Invalid signature size.'
openssl dgst -sha256 -verify "$work/publisher.pem" -signature "$bundle/manifest.sig" "$bundle/manifest" > /dev/null ||
    refuse 'The signature does not match the trusted publisher.'

{
    read -r format
    read -r platform
    read -r version
    read -r commit
    read -r state
    read -r rust
} < "$bundle/manifest"
[ "$format" = pappaya-preview-v1 ] || refuse 'Unknown release format.'
[ "$platform" = "$target" ] || refuse "This machine requires $target."
[ "$commit" = "$trusted_commit" ] || refuse 'The source commit differs from the trusted commit.'
[ "$state" = "$trusted_state" ] || refuse 'The source state differs from the trusted state.'
for number in "$version" "$rust"; do
    [[ $number =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || refuse 'Invalid version.'
done

files=(bin/pappaya kit/pappaya/SKILL.md kit/pappaya/llms.txt LICENSE LICENSE-MIT-0 NOTICE THIRD-PARTY-NOTICES)
for dir in bin kit kit/pappaya; do
    [ -d "$release/$dir" ] && [ ! -L "$release/$dir" ] || refuse "Missing or unsafe folder $dir."
    mkdir "$bundle/$dir"
done
printf '%s\n' "$format" "$target" "$version" "$commit" "$state" "$rust" > "$work/expected"
for name in "${files[@]}"; do
    stage "$name"
    digest=$(openssl dgst -sha256 < "$bundle/$name" | awk '{print $NF}')
    printf '%s  %s\n' "$digest" "$name" >> "$work/expected"
done
cmp -s "$work/expected" "$bundle/manifest" || refuse 'The files do not match the signed manifest.'
chmod 700 "$bundle/bin/pappaya"
reported=$("$bundle/bin/pappaya" --version) || refuse 'The CLI version check failed.'
[ "$reported" = "pappaya $version" ] || refuse 'The CLI version does not match.'

already_installed() {
    local name
    [ -x "$current/bin/pappaya" ] || return 1
    for name in bin kit kit/pappaya; do
        [ -d "$current/$name" ] && [ ! -L "$current/$name" ] || return 1
    done
    for name in manifest manifest.sig "${files[@]}"; do
        [ -f "$current/$name" ] && [ ! -L "$current/$name" ] &&
            cmp -s "$current/$name" "$bundle/$name" || return 1
    done
}

if [ -L "$prefix" ]; then
    refuse 'The preview folder is a symbolic link.'
elif [ -e "$prefix" ]; then
    [ -d "$prefix" ] && [ -O "$prefix" ] && [ -n "$(find "$prefix" -prune -type d -perm 700 -print)" ] ||
        refuse 'The preview folder must be private and owned by you.'
else
    mkdir "$prefix"
fi
if [ -L "$current" ]; then
    slot=$(readlink "$current")
    [[ $slot =~ ^release\.[A-Za-z0-9]+$ && ! -L $prefix/$slot ]] || refuse 'Unexpected preview link.'
elif [ -e "$current" ]; then
    refuse 'The current preview path is occupied.'
fi
if ! already_installed; then
    slot=release.${work##*.}
    [ ! -e "$prefix/$slot" ] && [ ! -L "$prefix/$slot" ] || refuse 'Run the installation again.'
    mv "$bundle" "$prefix/$slot"
    ln -s "$slot" "$prefix/$slot/next"
    if [ "$target" = aarch64-apple-darwin ]; then
        mv -hf "$prefix/$slot/next" "$current"
    else
        mv -Tf "$prefix/$slot/next" "$current"
    fi
fi

printf 'Verified Pappaya %s for %s from %s (%s).\n' "$version" "$target" "$commit" "$state"
printf 'CLI at %s/bin/pappaya\nAgent kit at %s/kit/pappaya\n' "$current" "$current"
printf 'Native builds need rustc %s and a system linker.\n' "$rust"
if [ ! -x "${RUSTUP_HOME:-$HOME/.rustup}/toolchains/$rust-$target/bin/rustc" ]; then
    printf 'Pinned Rust not found. With rustup, run: rustup toolchain install %s --profile minimal\n' "$rust"
fi
