#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
jar=$(realpath "${TLA2TOOLS_JAR:?use a local tla2tools.jar}")
mkdir -p "$root/target"
work=$(mktemp -d "$root/target/redrive.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cd "$work"
cp "$root"/specs/tla/{RedriveCuts.cfg,RedriveCuts.tla,AttemptTracking.tla,RecoveryCuts.tla} .
check() {
    java -Xmx256m -cp "$jar" tlc2.TLC \
        -workers 1 -seed 0 -fp 0 RedriveCuts > log
}
check || { tail -40 log >&2; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' log
grep -Fx '125 states generated, 74 distinct states found, 0 states left on queue.' log
awk -f "$root/scripts/tlc-replay-rows.awk" log | LC_ALL=C sort -u > rows
diff -u "$root/crates/workspace_tests/tests/fixtures/redrive_cuts.txt" rows
mutate() {
    local status=0
    cp "$root/specs/tla/$1.tla" "$1.tla"
    sed -i "$2" "$1.tla"
    check || status=$?
    if [[ $status != 12 ]] || ! grep -Fx "Error: Invariant $3 is violated." log; then
        echo "Expected $3 violation for $2, got status $status" >&2
        exit 1
    fi
    cp "$root/specs/tla/$1.tla" "$1.tla"
}
mutate AttemptTracking 's/epoch, 1, fence/epoch, epoch, fence/' Budget
mutate AttemptTracking 's/current = incoming/current[2] = incoming[2]/' NoLeak
mutate AttemptTracking 's/epoch = binding/epoch >= binding/' NoLeak
mutate RecoveryCuts 's/ticket |-> ticket/ticket |-> [ticket EXCEPT ![2] = IF ticket[1] = 2 THEN 1 ELSE @]/' ReplayMatches
