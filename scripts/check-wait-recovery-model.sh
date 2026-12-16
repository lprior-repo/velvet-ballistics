#!/usr/bin/env bash
# Bounded TLC check of WaitRecovery and regeneration of its observable
# transition fixture. Bounded model checking only: no Rust equivalence claim
# beyond the fixture replayed by the wait simulation tests.
set -euo pipefail
: "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
jar=$(realpath "$TLA2TOOLS_JAR")
[[ -f "$jar" && -r "$jar" ]] || { echo "Unreadable jar: $jar" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp "$root"/specs/WaitRecovery.{tla,cfg} "$work/"
cd "$work"
# Graph counts alone cannot detect removal of safety or progress checks.
awk 'NF && $1 != "\\*" {$1=$1; print}' WaitRecovery.cfg > normalized.cfg
diff -u - normalized.cfg <<'CFG'
SPECIFICATION Spec
CONSTANTS
MaxReopen = 3
MaxArm = 2
QueueBound = 2
MaxSubmit = 3
INVARIANT
TypeOK
JournalPrefix
AtMostOneResolution
NoResolutionWithoutSchedule
VolatileIsRecOfDurable
ExecutedBound
PROPERTY
JournalGrows
StaleNeverChangesJournal
RefusalLeavesOnlyResolution
DispatchAuthority
EnqueueAuthority
FullQueueRejects
IdleTickFiresDue
PausedIdleTickIsNoop
ReopenRebuilds
Termination
CONSTRAINT StateConstraint
CFG

java -XX:+UseParallelGC -Xmx384m -cp "$jar" tlc2.TLC \
    -workers 1 -seed 0 -fp 0 -dump dot graph.dot \
    -config WaitRecovery.cfg WaitRecovery | tee tlc.log
grep -Fxq 'Model checking completed. No error has been found.' tlc.log
grep -Fxq '75675 states generated, 13390 distinct states found, 0 states left on queue.' tlc.log
rustc --edition=2024 -Dwarnings "$root/verification/wait-recovery-project.rs" -o project
./project graph.dot > transitions.txt
diff -u "$root/crates/vb_runtime/tests/fixtures/wait_recovery.txt" transitions.txt
grep -Fxq '# transitions=820 states=130' transitions.txt
