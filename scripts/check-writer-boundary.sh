#!/usr/bin/env bash
# Regenerate the oracle for owned_writer::registry::tests::writer_boundary_replays_every_tlc_path.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
jar=$(realpath "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to tla2tools.jar}")
work=$(mktemp -d "$(realpath "${TMPDIR:-/tmp}")/writer-boundary.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cd "$work"
model="$root/specs/tla/WriterBoundary.tla"
cp "$root/specs/tla/WriterBoundary.cfg" "$model" .

check() {
    java -Xmx256m -Djava.io.tmpdir="$work" -cp "$jar" tlc2.TLC \
        -workers 1 -seed 0 -fp 0 -config WriterBoundary.cfg WriterBoundary
}
check >clean.log 2>&1 || { cat clean.log >&2; exit 1; }
grep -F 'Model checking completed. No error has been found.' clean.log
grep -F '124 distinct states found, 0 states left on queue.' clean.log
awk -f "$root/scripts/tlc-replay-rows.awk" clean.log | LC_ALL=C sort >rows
diff -u "$root/crates/vb_storage/tests/fixtures/writer_boundary.txt" rows

# TLC exit 12 is a safety violation. A parse error, JVM failure or another
# invariant failing instead is not evidence that the named control worked.
reject() {
    local defect=$1 invariant=$2 status=0
    sed "$3" "$model" >WriterBoundary.tla
    check >"$defect.log" 2>&1 || status=$?
    if [[ $status != 12 ]] || ! grep -Fx "Error: Invariant $invariant is violated." "$defect.log"; then
        echo "$defect: expected $invariant violation, TLC exited $status" >&2
        cat "$defect.log" >&2
        exit 1
    fi
    echo "Rejected $defect"
}
reject overwrite-first-reason FirstFault 's/(IF slot = "ok" THEN reason ELSE slot)/reason/'
reject release-under-contention Retained 's/IF blocked .*slot # "ok" THEN slot/IF slot # "ok" THEN slot/'
reject mask-exhaustion Closed 's/IF sealed\x27 THEN "exhausted" ELSE IF op/IF sealed\x27 THEN "busy" ELSE IF op/'
