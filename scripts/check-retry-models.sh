#!/usr/bin/env bash
set -euo pipefail
[[ $# -eq 0 || ( $# -eq 1 && $1 == --update-fixture ) ]] || { echo "Usage: $0 [--update-fixture]" >&2; exit 2; }

: "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
if [[ ! -f "$TLA2TOOLS_JAR" || ! -r "$TLA2TOOLS_JAR" ]]; then
    printf 'Cannot read %s\n' "$TLA2TOOLS_JAR" >&2
    exit 1
fi
jar=$(realpath "$TLA2TOOLS_JAR")
specs=$(cd "$(dirname "$0")/../specs" && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

for cfg in RetryFSM RetryFSM_test RetryJournal RetryJournal_test ResumeStateMachine; do
    cp "$specs/$cfg.cfg" "$work/"
    printf '[%s]\n' "$cfg" >> "$work/configs"
    awk 'NF {$1=$1; print}' "$work/$cfg.cfg" >> "$work/configs"
done
diff -u - "$work/configs" <<'CONFIGS'
[RetryFSM]
SPECIFICATION Spec
CONSTANT
RunId = {1, 2}
StepId = {1, 2}
MaxAttemptsValue = 2
INVARIANT
TypeOK
NoImplicitRetry
INVARIANT
NoDoubleRetryAfterExhaustion
INVARIANT
RetryExhaustionIsTyped
INVARIANT
NoSilentSaturation
INVARIANT
FramePCResetOnRetry
PROPERTY
EventuallyTerminalOrExhausted
CHECK_DEADLOCK FALSE
[RetryFSM_test]
SPECIFICATION Spec
CONSTANT
RunId = {1}
StepId = {1, 2}
MaxAttemptsValue = 3
INVARIANT
NoDoubleRetryAfterExhaustion
[RetryJournal]
SPECIFICATION Spec
CONSTANT
RunId = {1}
SeqId = {0, 1}
StepId = {1}
AttemptId = {0, 1}
INVARIANT TypeOK
INVARIANT StoredEventsHaveTheirOwnKey
INVARIANT AbsentKeysAreNull
INVARIANT RowsHaveNoHole
INVARIANT InsertedCountEqualsStoredKeyCount
INVARIANT AcceptedQueuedDuplicateDoesNotInsert
INVARIANT AcceptedDuplicateMatchesStoredEvent
INVARIANT HistoryMatchesStoredKeys
INVARIANT SameStepAttemptDifferentSeqCanCoexist
CONSTRAINT StateConstraint
CHECK_DEADLOCK FALSE
[RetryJournal_test]
SPECIFICATION Spec
CONSTANT
RunId = {1}
SeqId = {0, 1}
StepId = {1, 2}
AttemptId = {0, 1}
INVARIANT
TypeOK
StoredEventsHaveTheirOwnKey
RowsHaveNoHole
AcceptedQueuedDuplicateDoesNotInsert
AcceptedDuplicateMatchesStoredEvent
HistoryMatchesStoredKeys
CONSTRAINT StateConstraint
CHECK_DEADLOCK FALSE
[ResumeStateMachine]
SPECIFICATION Spec
CONSTANTS
RunIds = {r1, r2}
MaxJournalLength = 5
MaxOpLogLength = 10
INVARIANT TypeOK
INVARIANT ResumingImpliesResumedJournal
INVARIANT SuccessfulResumeHasResumedJournal
INVARIANT DriveFailureLeavesResumedJournal
INVARIANT RecordedDriveFailuresHaveResumedJournal
INVARIANT AppendFailureRollsBackToResumable
INVARIANT DriveContinueAfterResumedAppend
INVARIANT JournalMatchesLog
CONSTRAINT StateConstraint
CHECK_DEADLOCK FALSE
CONFIGS

check_model() {
    local model=$1 cfg=$2 variant=$3 property=${4:-}
    local dir="$work/$cfg-$variant" status=0 generated distinct
    local expected=12 diagnostic="Invariant $property is violated."
    if [[ $variant == no-fairness ]]; then
        expected=13
        diagnostic="Temporal property $property was violated."
    fi
    case "$cfg" in
        RetryFSM) generated=16132 distinct=2664 ;;
        RetryFSM_test) generated=540 distinct=134 ;;
        RetryJournal) generated=6929 distinct=433 ;;
        RetryJournal_test) generated=87073 distinct=2721 ;;
        ResumeStateMachine) generated=36221 distinct=12552 ;;
        *) echo "Unknown TLC configuration $cfg" >&2; exit 1 ;;
    esac
    mkdir "$dir"
    cp "$work/$cfg.cfg" "$dir/"
    cp "$work/$variant/$model.tla" "$dir/"
    printf '%s.cfg (%s)\n' "$cfg" "$variant"
    (
        cd "$dir" || exit 1
        java -XX:+UseParallelGC -Xmx512m -cp "$jar" tlc2.TLC \
            -workers 1 -seed 0 -fp 0 -config "$cfg.cfg" "$model"
    ) >"$dir/tlc.log" 2>&1 || status=$?
    if [[ "$variant" == baseline ]]; then
        if [[ $status == 0 ]] &&
            grep -Fxq 'Model checking completed. No error has been found.' "$dir/tlc.log" &&
            { [[ $cfg != RetryFSM ]] || grep -Fq 'Finished checking temporal properties' "$dir/tlc.log"; } &&
            grep -Fx "$generated states generated, $distinct distinct states found, 0 states left on queue." "$dir/tlc.log"; then
            return
        fi
    elif [[ $status == "$expected" ]] && grep -Fxq "Error: $diagnostic" "$dir/tlc.log"; then
        printf 'Mutant caught by %s\n' "$property"
        return
    fi
    tail -60 "$dir/tlc.log" >&2
    printf 'Unexpected TLC outcome for %s (%s), exit %s\n' "$cfg" "$variant" "$status" >&2
    exit 1
}

mkdir "$work"/{baseline,accept-all,ignore-action,accept-gap,write-on-refusal}
cp "$specs"/{RetryFSM,RetryJournal,ResumeStateMachine}.tla "$work/baseline/"

mkdir "$work"/{retry-exhausted,no-fairness,implicit-retry}
fsm="$work/baseline/RetryFSM.tla"
sed '/error |-> "RetryExhausted"/s/state |-> "Failed"/state |-> "Running"/' \
    "$fsm" > "$work/retry-exhausted/RetryFSM.tla"
sed '/^Spec ==/s/ Fairness$/ TRUE/' "$fsm" > "$work/no-fairness/RetryFSM.tla"
sed '/CASE failureType/s/step \\notin retrySteps/FALSE/' "$fsm" > "$work/implicit-retry/RetryFSM.tla"

journal="$work/baseline/RetryJournal.tla"
if [[ $(grep -Fc 'ELSE IF events[k] = e THEN' "$journal") != 1 ]]; then
    echo 'Expected one queued duplicate equality check in RetryJournal.tla' >&2
    exit 1
fi
sed 's/ELSE IF events\[k\] = e THEN/ELSE IF TRUE THEN/' "$journal" >"$work/accept-all/RetryJournal.tla"
sed 's/ELSE IF events\[k\] = e THEN/ELSE IF [events[k] EXCEPT !.action = e.action] = e THEN/' \
    "$journal" >"$work/ignore-action/RetryJournal.tla"
sed 's/~Continues(k) THEN/FALSE THEN/' "$journal" >"$work/accept-gap/RetryJournal.tla"

sed -f - "$work/baseline/ResumeStateMachine.tla" >"$work/write-on-refusal/ResumeStateMachine.tla" <<'SED'
/^AppendResumedEventFail(r) ==/,/^ResumeDriveContinue(r) ==/ {
    s|UNCHANGED <<journal, driveFailures>>|CanAppendJournal /\\ journal' = AppendJournal("Resumed", r) /\\ UNCHANGED driveFailures|
}
SED

check_model ResumeStateMachine ResumeStateMachine baseline
check_model ResumeStateMachine ResumeStateMachine write-on-refusal JournalMatchesLog
for model in RetryFSM RetryJournal; do
    for cfg in "$model" "${model}_test"; do
        check_model "$model" "$cfg" baseline
    done
done
for variant in accept-all ignore-action; do
    for cfg in RetryJournal RetryJournal_test; do
        check_model RetryJournal "$cfg" "$variant" AcceptedDuplicateMatchesStoredEvent
    done
done
for cfg in RetryJournal RetryJournal_test; do
    check_model RetryJournal "$cfg" accept-gap RowsHaveNoHole
done
for cfg in RetryFSM RetryFSM_test; do
    check_model RetryFSM "$cfg" retry-exhausted NoDoubleRetryAfterExhaustion
done
check_model RetryFSM RetryFSM no-fairness EventuallyTerminalOrExhausted
check_model RetryFSM RetryFSM implicit-retry NoImplicitRetry

fixture="$specs/../crates/vb_runtime/tests/fixtures/retry_failure.txt"
awk -f "$specs/../scripts/tlc-replay-rows.awk" "$work"/{RetryFSM,RetryFSM_test}-baseline/tlc.log | LC_ALL=C sort -u > "$work/rows"
if [[ ${1:-} != --update-fixture ]]; then
    diff -u "$fixture" "$work/rows"
fi
work=$(realpath "$work")
(
    cd "$specs/.."
    rustc --edition 2024 -Dwarnings verification/retry-journal-project.rs \
        -o "$work/retry-journal-project"
    TLA2TOOLS_JAR="$jar" "$work/retry-journal-project" "$work"
    cargo dst replay-retry "$work/projection/retry-journal-traces.txt" | tee "$work/replay.log"
    grep -Fxq 'RetryJournal replay passed 2672 transitions' "$work/replay.log"
)
if [[ ${1:-} == --update-fixture ]]; then
    cp "$work/rows" "$fixture"
fi
