#!/usr/bin/env bash
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
crates_io=registry+https://github.com/rust-lang/crates.io-index
index_url=https://index.crates.io
channel_url=https://static.rust-lang.org/dist/channel-rust-stable.toml
default_exceptions=.github/freshness-exceptions.toml
usage='usage: ci/freshness.sh [lockfile PATH] [toolchain PATH] [workflow PATH] [exceptions PATH], each repeatable but exceptions, paths from the repository root'
tick=$'\x60'
sha_pattern='^[0-9a-f]{40}$'
uses_key="(^|[^A-Za-z0-9_-])uses[\"']?[[:space:]]*:"
uses_line="^[[:space:]]*(-[[:space:]]+)?uses:[[:space:]]+([^[:space:]\"'{}#,]+)[[:space:]]*$"
action_pattern='^([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+)(/[^@]*)?@([^@]+)$'
row_pattern='^(crate|version|requirement|approval) = ("([^"\\]*)"|'"'"'([^'"'"']*)'"'"')[[:space:]]*$'
blank_pattern='^[[:space:]]*$'
form_requirement="^error: failed to select a version for the requirement ${tick}([^ ${tick}]+) = \"([^\"]*)\"${tick}$"
form_requirement_by="^required by package ${tick}([^${tick}]+)${tick}$"
form_conflict="^error: failed to select a version for ${tick}([^${tick}]+)${tick}\.$"
form_conflict_by="^    \.\.\. required by package ${tick}([^${tick}]+)${tick}$"
form_conflict_meets="^versions that meet the requirements ${tick}([^${tick}]+)${tick}( \(locked to [^)]*\))? are: "
lockfiles=()
toolchains=()
workflows=()
exceptions=
lockfile=
ex_crate=()
ex_version=()
ex_requirement=()
ex_approval=()
newest_rust=
probe_result=
probe_requirement=
behind=0

refuse() {
    printf 'freshness: refused: %s\n' "$1" >&2
    exit 2
}

need() {
    command -v "$1" > /dev/null || refuse "$1 is not on PATH"
}

plural() {
    if [ "$1" -eq 1 ]; then
        printf '1 %s' "$2"
    else
        printf '%s %ss' "$1" "$2"
    fi
}

published() {
    local line
    while IFS= read -r line || [ -n "$line" ]; do
        line=${line//"$repo/"/}
        line=${line//"$repo"/.}
        [ -z "${HOME:-}" ] || line=${line//"$HOME/"/"~/"}
        printf '%s\n' "$line"
    done
}

prefixed() {
    awk -v prefix="$1" '{ print ($0 == "" ? prefix : prefix " " $0) }'
}

fetch() {
    curl --fail --silent --show-error --location --proto '=https' --tlsv1.2 --retry 5 "$1"
}

index_path() {
    local name
    name=$(printf '%s' "$1" | tr '[:upper:]' '[:lower:]')
    case ${#name} in
        1) printf '1/%s' "$name" ;;
        2) printf '2/%s' "$name" ;;
        3) printf '3/%s/%s' "${name:0:1}" "$name" ;;
        *) printf '%s/%s/%s' "${name:0:2}" "${name:2:2}" "$name" ;;
    esac
}

release_plan() {
    jq -r -s --arg name "$1" --arg current "$2" '
        def key: split("+")[0] | split("-")[0] | split(".") | map(tonumber);
        def stable: split("+")[0] | contains("-") | not;
        if any(.[]; type != "object" or (.vers | type) != "string" or (.yanked | type) != "boolean"
            or (.name | type) != "string" or (.name | ascii_downcase) != ($name | ascii_downcase))
        then error("not an index entry") else . end
        | ([.[] | select((.yanked | not) and (.vers | stable)) | .vers] | sort_by(key) | reverse) as $eligible
        | select($eligible | length > 0)
        | $eligible[0] as $newest
        | (map(select(.vers == $current)) | first) as $entry
        | (if $current == $newest then "newest"
            elif $entry == null then "not in the index"
            elif $entry.yanked then "yanked"
            elif ($current | stable | not) then "a pre-release"
            else "older" end) as $state
        | "\($newest)\t\($state)", ($eligible[1:][] | select($state != "older" or key > ($current | key)))'
}

without_path() {
    printf '%s' "${1% (*}"
}

blocking_requirement() {
    local first line package='' wanted='' reason='' crate
    IFS= read -r first || return 1
    if [[ $first =~ $form_requirement ]]; then
        wanted="${BASH_REMATCH[1]} = \"${BASH_REMATCH[2]}\""
        while IFS= read -r line; do
            if [[ $line =~ $form_requirement_by ]]; then
                package=${BASH_REMATCH[1]}
                break
            fi
        done
        [ -n "$package" ] || return 1
        printf '%s requires %s' "$(without_path "$package")" "$wanted"
    elif [[ $first =~ $form_conflict ]]; then
        crate=${BASH_REMATCH[1]}
        IFS= read -r line && [[ $line =~ $form_conflict_by ]] || return 1
        package=${BASH_REMATCH[1]}
        while IFS= read -r line; do
            if [ -z "$wanted" ]; then
                [[ ! $line =~ $form_conflict_meets ]] || wanted="$crate = \"${BASH_REMATCH[1]}\""
            elif [ -n "$line" ]; then
                reason=$line
                break
            fi
        done
        [ -n "$wanted" ] && [ -n "$reason" ] || return 1
        printf '%s requires %s: %s' "$(without_path "$package")" "$wanted" "$reason"
    else
        return 1
    fi
}

probe() {
    probe_result=
    probe_requirement=
    if CARGO_TERM_COLOR=never cargo update --dry-run --manifest-path "$1" -p "$2" --precise "$3" > /dev/null 2> "$work/probe.txt"; then
        probe_result=taken
        return 0
    fi
    sed -n '/^error: /,$p' "$work/probe.txt" | published > "$work/error.txt"
    if ! probe_requirement=$(blocking_requirement < "$work/error.txt"); then
        printf 'freshness: refused: cargo update --precise %s failed on %s in %s, and not in its resolver:\n' "$3" "$2" "$lockfile" >&2
        published < "$work/probe.txt" | prefixed 'freshness: refused: cargo:' >&2
        exit 2
    fi
    probe_result=blocked
}

lock_packages() {
    awk -v file="$1" '
        BEGIN { q = "\047" }
        function finish() {
            if (inside && (name == "" || version == "")) {
                printf "freshness: refused: %s: a [[package]] entry has no name or no version\n", file > "/dev/stderr"
                bad = 1
            } else if (inside) {
                printf "%s\t%s\t%s\n", name, version, source
            }
            name = ""; version = ""; source = ""; inside = 0
        }
        /^[ \t]*\[\[[ \t]*package[ \t]*\]\][ \t]*$/ { finish(); inside = 1; next }
        /^[ \t]*\[/ { finish(); next }
        inside && /^[ \t]*(name|version|source)[ \t]*=/ {
            line = $0
            sub(/^[ \t]*/, "", line)
            key = line
            sub(/[ \t]*=.*$/, "", key)
            value = line
            sub(/^[^=]*=[ \t]*/, "", value)
            sub(/[ \t]*$/, "", value)
            if (value !~ /^"[^"\\]*"$/ && value !~ ("^" q "[^" q "]*" q "$")) {
                printf "freshness: refused: %s:%d: %s is not one quoted string\n", file, NR, key > "/dev/stderr"
                bad = 1
                next
            }
            value = substr(value, 2, length(value) - 2)
            if (key == "name") name = value
            else if (key == "version") version = value
            else source = value
        }
        END { finish(); exit bad }
    ' "$1"
}

read_exceptions() {
    local file=$1 line number=0 open=0 key value crate='' version='' requirement='' approval=''
    [ -f "$file" ] || refuse "$file does not exist"
    while IFS= read -r line || [ -n "$line" ]; do
        number=$((number + 1))
        if [[ $line =~ $blank_pattern ]]; then
            continue
        elif [ "$line" = '[[exception]]' ]; then
            [ "$open" -eq 0 ] || keep_exception "$crate" "$version" "$requirement" "$approval"
            open=1 crate='' version='' requirement='' approval=''
        elif [ "$open" -eq 1 ] && [[ $line =~ $row_pattern ]]; then
            key=${BASH_REMATCH[1]}
            value=${BASH_REMATCH[3]}${BASH_REMATCH[4]}
            [ -z "${!key}" ] || refuse "$file:$number: $key is given twice in one exception"
            printf -v "$key" '%s' "$value"
        else
            refuse "$file:$number: expected [[exception]] or crate, version, requirement or approval = one quoted string"
        fi
    done < "$file"
    [ "$open" -eq 0 ] || keep_exception "$crate" "$version" "$requirement" "$approval"
}

keep_exception() {
    [ -n "$1" ] && [ -n "$2" ] && [ -n "$3" ] && [ -n "$4" ] \
        || refuse "$exceptions: every exception names a crate, a version, a requirement and an approval"
    [[ $4 == https://* ]] || refuse "$exceptions: the approval of $1 $2 is not an https link"
    ex_crate+=("$1")
    ex_version+=("$2")
    ex_requirement+=("$3")
    ex_approval+=("$4")
}

judge_exceptions() {
    local name=$1 current=$2 newest=$3 requirement=$4 resolvable=$5 k=0 excepted=1
    while [ "$k" -lt "${#ex_crate[@]}" ]; do
        if [ "${ex_crate[k]}" != "$name" ]; then
            :
        elif [ "${ex_version[k]}" != "$newest" ] || [ "${ex_requirement[k]}" != "$requirement" ]; then
            printf 'lapsed exception: crate %s %s, blocked by %s, recorded at %s\n' \
                "$name" "${ex_version[k]}" "${ex_requirement[k]}" "${ex_approval[k]}"
        elif [ "$resolvable" != "$current" ]; then
            printf 'exception not applied: crate %s %s, blocked by %s, recorded at %s: the lockfile holds %s, not %s, the newest release Cargo takes\n' \
                "$name" "$newest" "$requirement" "${ex_approval[k]}" "$current" "$resolvable"
        else
            printf 'excepted: crate %s %s, blocked by %s, recorded at %s\n' "$name" "$newest" "$requirement" "${ex_approval[k]}"
            excepted=0
        fi
        k=$((k + 1))
    done
    return "$excepted"
}

check_crate() {
    local manifest=$1 name=$2 current=$3 releases plan newest state note='' candidate resolvable requirement
    releases=$(fetch "$index_url/$(index_path "$name")") || refuse "the crates.io index entry of $name cannot be read"
    [ -n "$releases" ] || refuse "the crates.io index lists no release of $name"
    plan=$(printf '%s\n' "$releases" | release_plan "$name" "$current" 2> /dev/null) \
        || refuse "the crates.io index entry of $name is not a list of releases of $name"
    [ -n "$plan" ] || refuse "the crates.io index lists no stable, unyanked release of $name"
    IFS=$'\t' read -r newest state <<< "$(printf '%s\n' "$plan" | sed -n 1p)"
    [ "$state" != newest ] || return 0
    [ "$state" = older ] || note=", $state"
    probe "$manifest" "$name@$current" "$newest"
    if [ "$probe_result" = taken ]; then
        printf 'behind: crate %s %s in %s%s, newest stable %s\n' "$name" "$current" "$lockfile" "$note" "$newest"
        behind=$((behind + 1))
        return 0
    fi
    requirement=$probe_requirement
    cp "$work/error.txt" "$work/blocked.txt"
    resolvable=$current
    for candidate in $(printf '%s\n' "$plan" | sed 1d); do
        probe "$manifest" "$name@$current" "$candidate"
        if [ "$probe_result" = taken ]; then
            resolvable=$candidate
            break
        fi
    done
    printf 'resolver-blocked: crate %s %s in %s%s, newest stable %s, newest resolvable %s\n' \
        "$name" "$current" "$lockfile" "$note" "$newest" "$resolvable"
    printf 'resolver-blocked: blocking requirement: %s\n' "$requirement"
    prefixed 'resolver-blocked: resolver error:' < "$work/blocked.txt"
    judge_exceptions "$name" "$current" "$newest" "$requirement" "$resolvable" || behind=$((behind + 1))
}

check_lockfile() {
    local manifest packages from_crates_io total name current source
    lockfile=$1
    manifest=$(dirname "$lockfile")/Cargo.toml
    [ -f "$lockfile" ] || refuse "$lockfile does not exist"
    [ -f "$manifest" ] || refuse "$lockfile has no Cargo.toml beside it for the resolver"
    packages=$(lock_packages "$lockfile") || exit 2
    [ -n "$packages" ] || refuse "$lockfile holds no [[package]] entry"
    from_crates_io=$(printf '%s\n' "$packages" | awk -F '\t' -v source="$crates_io" '$3 == source { n++ } END { print n + 0 }')
    total=$(printf '%s\n' "$packages" | awk 'END { print NR }')
    printf 'checked: %s: %s from crates.io, %s\n' "$lockfile" "$(plural "$from_crates_io" crate)" \
        "$(plural "$((total - from_crates_io))" 'other package')"
    while IFS=$'\t' read -r name current source; do
        [ "$source" = "$crates_io" ] || continue
        check_crate "$manifest" "$name" "$current"
    done <<< "$packages"
}

check_toolchain() {
    local file=$1 channel
    [ -f "$file" ] || refuse "$file does not exist"
    channel=$(sed -n 's/^[[:space:]]*channel[[:space:]]*=[[:space:]]*"\([^"]*\)"[[:space:]]*$/\1/p' "$file")
    [ -n "$channel" ] && [ "$(printf '%s\n' "$channel" | awk 'END { print NR }')" -eq 1 ] || refuse "$file does not name one channel"
    if [ -z "$newest_rust" ]; then
        fetch "$channel_url" > "$work/channel.toml" || refuse "$channel_url cannot be read"
        newest_rust=$(awk '
            /^\[pkg\.rust\][ \t]*$/ { inside = 1; next }
            /^\[/ { inside = 0 }
            inside && !found && /^version = "/ { sub(/^version = "/, ""); sub(/[ "].*$/, ""); print; found = 1 }
        ' "$work/channel.toml")
        [ -n "$newest_rust" ] || refuse "the Rust stable channel names no rust version"
    fi
    printf 'checked: %s: toolchain %s\n' "$file" "$channel"
    if [ "$channel" != "$newest_rust" ]; then
        printf 'behind: toolchain %s in %s, newest stable %s\n' "$channel" "$file" "$newest_rust"
        behind=$((behind + 1))
    fi
}

check_workflow() {
    local file=$1 line number=0 actions=() unread=() action repository ref tag latest pinned
    [ -f "$file" ] || refuse "$file does not exist"
    while IFS= read -r line || [ -n "$line" ]; do
        number=$((number + 1))
        [[ $line =~ $uses_key ]] || continue
        if [[ $line =~ $uses_line ]] && [[ ${BASH_REMATCH[2]} =~ ^(\./|docker://) ]]; then
            continue
        elif [[ $line =~ $uses_line ]] && [[ ${BASH_REMATCH[2]} =~ $action_pattern ]]; then
            actions+=("${BASH_REMATCH[0]}")
        else
            unread+=("$file:$number: $line")
        fi
    done < "$file"
    if [ "${#unread[@]}" -gt 0 ]; then
        printf 'freshness: refused: %s: write each action on a line of its own as uses: OWNER/REPOSITORY@REF, unquoted and outside a flow mapping:\n' "$file" >&2
        printf 'freshness: refused: %s\n' "${unread[@]}" >&2
        exit 2
    fi
    printf 'checked: %s: %s\n' "$file" "$(plural "${#actions[@]}" action)"
    for action in ${actions[@]+"${actions[@]}"}; do
        [[ $action =~ $action_pattern ]]
        repository=${BASH_REMATCH[1]}
        ref=${BASH_REMATCH[3]}
        tag=$(gh api "repos/$repository/releases/latest" --jq 'if .prerelease or .draft then empty else .tag_name end') \
            || refuse "the latest release of $repository cannot be read"
        [ -n "$tag" ] && [ "$tag" != null ] || refuse "$repository has no latest stable release"
        latest=$(gh api "repos/$repository/commits/$tag" --jq .sha) || refuse "the commit of $repository $tag cannot be read"
        if [[ $ref =~ $sha_pattern ]]; then
            pinned=$ref
        else
            pinned=$(gh api "repos/$repository/commits/$ref" --jq .sha) || refuse "the commit of $repository $ref cannot be read"
        fi
        [[ $latest =~ $sha_pattern ]] && [[ $pinned =~ $sha_pattern ]] || refuse "$repository: a commit lookup gave no SHA"
        if [ "$pinned" != "$latest" ]; then
            printf 'behind: action %s in %s, newest release %s at %s\n' "$action" "$file" "$tag" "$latest"
            behind=$((behind + 1))
        fi
    done
}

cd "$repo"
if [ "$#" -eq 0 ]; then
    lockfiles=(Cargo.lock)
    toolchains=(rust-toolchain.toml)
    for file in .github/workflows/*.yml .github/workflows/*.yaml; do
        [ ! -f "$file" ] || workflows+=("$file")
    done
    [ ! -f "$default_exceptions" ] || exceptions=$default_exceptions
fi
while [ "$#" -gt 0 ]; do
    [ "$#" -ge 2 ] || refuse "$usage"
    case $1 in
        lockfile) lockfiles+=("$2") ;;
        toolchain) toolchains+=("$2") ;;
        workflow) workflows+=("$2") ;;
        exceptions)
            [ -z "$exceptions" ] || refuse "exceptions is given twice"
            exceptions=$2
            ;;
        *) refuse "$usage" ;;
    esac
    shift 2
done
[ $((${#lockfiles[@]} + ${#toolchains[@]} + ${#workflows[@]})) -gt 0 ] || refuse "nothing to check; $usage"
need jq
[ "${#lockfiles[@]}" -eq 0 ] || need cargo
[ $((${#lockfiles[@]} + ${#toolchains[@]})) -eq 0 ] || need curl
[ "${#workflows[@]}" -eq 0 ] || need gh
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
[ -z "$exceptions" ] || read_exceptions "$exceptions"
for file in ${lockfiles[@]+"${lockfiles[@]}"}; do
    check_lockfile "$file"
done
for file in ${toolchains[@]+"${toolchains[@]}"}; do
    check_toolchain "$file"
done
for file in ${workflows[@]+"${workflows[@]}"}; do
    check_workflow "$file"
done
if [ "$behind" -eq 0 ]; then
    printf 'freshness: nothing behind\n'
    exit 0
fi
printf 'freshness: %s behind\n' "$behind"
exit 1
