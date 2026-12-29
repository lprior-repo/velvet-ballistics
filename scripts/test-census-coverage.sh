#!/usr/bin/env bash
# Exercise selector checks against real libtest output, not simulated logs.
set -euo pipefail
work=$(mktemp -d "${TMPDIR:-/tmp}/census-test.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
rustc --test -Cinstrument-coverage -o "$work/tests" - <<'RS'
#[test] fn replay() {}
#[test] #[ignore] fn skipped() {}
#[test] fn failed() { panic!("planted failure"); }
RS
source "$(dirname "$0")/census-coverage-run.sh"
run_replay "$work/tests" replay
[[ -s $work/run.profraw ]]
for selector in missing skipped failed; do
    if run_replay "$work/tests" "$selector" 2> "$work/error"; then
        echo "accepted invalid selector: $selector" >&2
        exit 1
    fi
    grep -Fq "$selector" "$work/error"
done
