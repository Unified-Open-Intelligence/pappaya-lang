#!/usr/bin/env bash
: 'Modified by Pappaya from Anthropic Rattle, rattle/tests/programs/variants.sh at 3237c1496bb7566637d2bacf51c67d8c984d4e56'
: 'Copyright 2026 Anthropic PBC'
: 'SPDX-License-Identifier: Apache-2.0'
set -euo pipefail

checker=$1
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

reject() {
    cat "$work/errors" >&2
    printf '%s\n' "$1" >&2
    exit 1
}

check() {
    printf '%s\n' "$1" > "$work/case.pap"
    local actual=0
    (cd "$work" && "$checker" check case.pap) > "$work/output" 2> "$work/errors" || actual=$?
    [[ $actual == "$2" ]] || reject "expected exit $2, got $actual"
    [[ ! -s "$work/output" ]] || reject "unexpected stdout"
}

passes() {
    check "$1" 0
    [[ ! -s "$work/errors" ]] || reject "unexpected stderr"
}

fails() {
    check "$1" 3
    local header first reason
    {
        IFS= read -r header && IFS= read -r first
    } < "$work/errors" || reject "missing first diagnostic"
    [[ $header == "$2 ("* ]] || reject "expected: $2"
    [[ $first == '  '* && $first != '  = '* ]] || reject "missing first message"
    for reason in "${@:3}"; do
        [[ $first == *"$reason"* ]] || { reject "expected: $reason"; }
    done
}

fails 'Display "hello".
Say the missing.' 'G0001 (E11) at case.pap, sentence 1' 'no form of exact English' 'fits this sentence'
fails 'Say "hello".
Say the missing.' 'G0005 (E4) at case.pap, sentence 2' "nothing named \`the missing\` exists here"
passes 'Let the missing be "hello".
Say the missing.'

fails 'Say 7 divided by 2.' 'G0009 (E5) at case.pap, sentence 1' 'drops the remainder'
passes 'Say 7 divided by 2 (the remainder is dropped).'
