#!/usr/bin/env bash
# Bounded TLC baselines only. No external effect or Rust equivalence claim.
set -euo pipefail
: "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
jar=$(realpath "$TLA2TOOLS_JAR")
[[ -f "$jar" && -r "$jar" ]] || { echo "Unreadable jar: $jar" >&2; exit 1; }
specs=$(cd "$(dirname "$0")/../specs/tla" && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

check_model() (
    local name=$1 generated=$2 distinct=$3
    mkdir "$work/$name"
    cd "$work/$name"
    cp "$specs/$name.tla" "$specs/$name.cfg" .
    # Graph counts alone cannot detect removal of safety or progress checks.
    awk 'NF {$1=$1; print}' "$name.cfg" > actual
    awk 'NF {$1=$1; print}' > expected
    diff -u expected actual
    java -XX:+UseParallelGC -Xmx384m -cp "$jar" tlc2.TLC \
        -workers 1 -seed 0 -fp 0 -config "$name.cfg" "$name" | tee tlc.log
    grep -Fxq 'Model checking completed. No error has been found.' tlc.log
    grep -Fxq "$generated states generated, $distinct distinct states found, 0 states left on queue." tlc.log
)

check_model AttemptTracking 3553 1877 <<'CFG'
SPECIFICATION Spec
CONSTANTS
    RunId = {1, 2}
    StepId = {1, 2}
    ActionId = {1}
    MaxAttempts = 3
    MaxEvents = 6
INVARIANT
    StateConstraint
    StaleCompletionRejected
    AttemptMonotonic
    PendingMatchesHistory
PROPERTY
    StalePreservesState
    CurrentCompletionAccepted
    CountersNeverDecrease
CFG

check_model RecoveryReplay 22977 18297 <<'CFG'
SPECIFICATION Spec
CONSTANTS
    RunId = {1}
    StepId = {1, 2}
    ActionId = {1}
    Attempt = {1}
    MaxEvents = 4
INVARIANT
    TypeOK
    NoDuplicateNonIdempotent
    ReplaySafe
PROPERTY
    RecoveryReadOnly
    ReplayOrder
    RecoveryProgress
CFG

check_model ShardOwnership 312 127 <<'CFG'
SPECIFICATION Spec
CONSTANTS
    RunId = {1, 2}
    ShardId = {0, 1, 2}
INVARIANT
    TypeOK
    SingleOwner
    RunOnExactlyOneShard
    NoPendingTransferConflict
PROPERTY
    TransferConsistency
CFG

check_model ShardScheduler 3710 1585 <<'CFG'
SPECIFICATION Spec
CONSTANTS
    ShardCount = 2
    RunId = {1, 2}
    Capacity = 2
    MaxAccepted = 5
INVARIANTS
    QueueBounded
    Accounting
PROPERTIES
    TickSafety
    StopSafety
    TickAllProgress
    ShutdownProgress
CFG
