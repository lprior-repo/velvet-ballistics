#!/usr/bin/env bash
# VB-150: check the bounded model and require the old sticky-terminal defect.
set -euo pipefail
export LC_ALL=C
: "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
TLA2TOOLS_JAR=$(realpath -- "$TLA2TOOLS_JAR")
[[ -f $TLA2TOOLS_JAR && -r $TLA2TOOLS_JAR ]] || { echo 'Unreadable TLC jar' >&2; exit 1; }
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
work=$(mktemp -d -- "${TMPDIR:-/tmp}/retry-retention.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cp "$root"/verification/tla/RetryRetention{.tla,.cfg,Sticky.cfg} "$work/"

# The control must change only Sticky, never the checked invariant or actions.
grep -Fxq 'INVARIANT CorrectSlot' "$work/RetryRetention.cfg" || {
    echo 'RetryRetention: missing CorrectSlot invariant' >&2
    exit 1
}
sed 's/^CONSTANT Sticky = FALSE$/CONSTANT Sticky = TRUE/' "$work/RetryRetention.cfg" >"$work/expected.cfg"
diff -u "$work/expected.cfg" "$work/RetryRetentionSticky.cfg"

run_tlc() (
    cd "$work" || exit 1
    java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 -seed 0 -fp 0 -config "$1" RetryRetention
)

# No exported fixture: pin the full reachable graph size as a vacuity check.
if ! run_tlc RetryRetention.cfg >"$work/base.log" 2>&1 ||
   ! grep -Fxq 'Model checking completed. No error has been found.' "$work/base.log" ||
   ! grep -Fxq '26 states generated, 12 distinct states found, 0 states left on queue.' "$work/base.log"; then
    cat "$work/base.log" >&2
    echo 'RetryRetention: expected exhaustive CorrectSlot check' >&2
    exit 1
fi

# TLC exit 12 is a safety violation. A tool or configuration failure is not evidence.
status=0
run_tlc RetryRetentionSticky.cfg >"$work/sticky.log" 2>&1 || status=$?
if [[ $status != 12 ]] ||
   ! grep -Fxq 'Error: Invariant CorrectSlot is violated.' "$work/sticky.log" ||
   ! grep -q '^State 2: <Fail ' "$work/sticky.log" ||
   ! grep -q '^State 3: <Retry ' "$work/sticky.log"; then
    cat "$work/sticky.log" >&2
    echo "RetryRetentionSticky: expected Fail -> Retry to violate CorrectSlot (exit $status)" >&2
    exit 1
fi
printf '%s\n' 'RetryRetention: 12 states checked. RetryRetentionSticky: CorrectSlot violated after Fail -> Retry.'
