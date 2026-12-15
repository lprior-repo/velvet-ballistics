#!/usr/bin/env bash
# Project every reachable StrictTimerRecovery transition onto a Rust replay.
set -euo pipefail
: "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
jar=$(realpath "$TLA2TOOLS_JAR")
[[ -f "$jar" && -r "$jar" ]] || { echo "Unreadable jar: $jar" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp "$root"/specs/StrictTimerRecovery.{tla,cfg} "$work/"
cd "$work"
awk 'NF {$1=$1; print}' StrictTimerRecovery.cfg > normalized.cfg
diff -u - normalized.cfg <<'CFG'
SPECIFICATION Spec
INVARIANT
Boundaries
Agreement
PROPERTY
Persistence
StaleRejected
Completion
CFG

java -XX:+UseParallelGC -Xmx384m -cp "$jar" tlc2.TLC \
    -workers 1 -seed 0 -fp 0 -dump dot graph.dot \
    -config StrictTimerRecovery.cfg StrictTimerRecovery | tee tlc.log
grep -Fxq 'Model checking completed. No error has been found.' tlc.log
grep -Fxq '70 states generated, 33 distinct states found, 0 states left on queue.' tlc.log
source_file="$root/scripts/strict-timer-oracle.rs"
rustc --edition=2024 -Dwarnings "$source_file" -o oracle
./oracle graph.dot > traces.txt
diff -u "$root/crates/vb_runtime/tests/fixtures/strict_timer_recovery.txt" traces.txt
rustc --edition=2024 -Dwarnings --test "$source_file" -o oracle-tests
STRICT_TIMER_DOT="$PWD/graph.dot" ./oracle-tests
