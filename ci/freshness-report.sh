#!/usr/bin/env bash
set -euo pipefail

usage='usage: ci/freshness-report.sh STATUS REPORT'
status=${1:?$usage}
report=${2:?$usage}

case $status in
    0) expected='^freshness: nothing behind$' incomplete=2 ;;
    1) expected='^freshness: [1-9][0-9]* behind$' incomplete=1 ;;
    *) printf 'Freshness check exited %s. See the run log.\n' "$status"; exit "$status" ;;
esac

if summary=$(tail -n 1 -- "$report") && [[ $summary =~ $expected ]]; then
    printf '%s\n' "$summary"
    exit "$status"
fi
printf 'Incomplete freshness report. See the run log.\n'
exit "$incomplete"
