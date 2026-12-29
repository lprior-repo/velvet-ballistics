#!/usr/bin/env bash
# VB-180: check the real poll replay projection and kill one defect per invariant.
set -euo pipefail
export LC_ALL=C
: "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
TLA2TOOLS_JAR=$(realpath -- "$TLA2TOOLS_JAR")
[[ -f $TLA2TOOLS_JAR && -r $TLA2TOOLS_JAR ]] || { echo "Unreadable jar: $TLA2TOOLS_JAR" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)
source_dir=$root/specs/tla
tmp=$(cd "${TMPDIR:-/tmp}" && pwd -P)
work=$(mktemp -d "$tmp/shutdown-poll.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cd "$work"
cp "$source_dir"/ShutdownPoll.{cfg,tla} .
diff -u ShutdownPoll.cfg - <<'CFG'
SPECIFICATION Spec
INVARIANTS OnlyReplies NoSpin AckCustody Receipt
PROPERTY Stops
CFG

run() {
    java -Djava.io.tmpdir="$work" -XX:+UseParallelGC -Xmx256m -cp "$TLA2TOOLS_JAR" tlc2.TLC \
        -workers 1 -seed 0 -fp 0 -config ShutdownPoll.cfg ShutdownPoll > tlc.log 2>&1
}
fail() {
    echo "ShutdownPoll: $*" >&2
    tail -40 tlc.log >&2
    exit 1
}
run || fail "TLC exited $?"
grep -Fx 'Model checking completed. No error has been found.' tlc.log || fail 'missing success'
grep -Fx '18 states generated, 15 distinct states found, 0 states left on queue.' tlc.log || fail 'unexpected state graph'
grep -F 'Finished checking temporal properties' tlc.log || fail 'Stops not checked'
awk -f "$root/scripts/tlc-replay-rows.awk" tlc.log | sort -u > rows
[[ $(wc -l < rows) -eq 12 ]] || fail 'expected 12 distinct replay rows'
diff -u "$root/crates/vb_ipc/tests/fixtures/shutdown_poll.txt" rows

mutant() {
    local name=$1 invariant=$2 edit=$3 status=0
    sed "$edit" "$source_dir/ShutdownPoll.tla" > ShutdownPoll.tla
    run || status=$?
    # TLC exit 12 is a safety violation. A tool error is not a killed mutant.
    [[ $status -eq 12 ]] || fail "$name: expected invariant violation, got exit $status"
    grep -Fxq "Error: Invariant $invariant is violated." tlc.log || fail "$name: expected $invariant"
    echo "ShutdownPoll: $name rejected by $invariant"
}
mutant spin-after-would-block NoSpin "s/immediate' = 0/immediate' = 1/"
mutant retain-hung-up-peer OnlyReplies "s/held' = 1/held' = 2/"
mutant poll-after-last-reply AckCustody "s/alive' = 0/alive' = 1/"
mutant lose-drained-ack Receipt 's/THEN 1 ELSE 0/THEN 0 ELSE 0/'
