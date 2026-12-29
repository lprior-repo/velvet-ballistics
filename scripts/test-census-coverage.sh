#!/usr/bin/env bash
# Exercise selector checks against real libtest output, not simulated logs.
set -euo pipefail
ulimit -c 0
work=$(mktemp -d "${TMPDIR:-/tmp}/census-test.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
rustc --test -Cinstrument-coverage -o "$work/tests" - <<'RS'
#[test] fn replay() {}
fn diagnostic() {
    use std::io::Write;
    writeln!(std::io::stderr(), "live diagnostic").expect("write diagnostic");
}
#[test] fn noisy() { diagnostic(); }
#[test] fn crashed() { diagnostic(); std::process::abort(); }
#[test] #[ignore] fn skipped() {}
#[test] fn failed() { diagnostic(); panic!("planted failure"); }
RS
source "$(dirname "$0")/census-coverage-run.sh"
run_replay "$work/tests" replay
run_replay "$work/tests" noisy
[[ -s $work/run.profraw ]]
for selector in missing skipped failed crashed; do
    if run_replay "$work/tests" "$selector" 2> "$work/error"; then
        echo "accepted invalid selector: $selector" >&2
        exit 1
    fi
    grep -Fq "$selector" "$work/error"
done
