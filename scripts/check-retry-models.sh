#!/usr/bin/env bash
# Usage: TLA2TOOLS_JAR=/path/to/tla2tools.jar scripts/check-retry-models.sh
# Tested with TLA+ tools v1.8.0. TLC exit code 12 means a safety violation.
set -euo pipefail

: "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
if [[ ! -f "$TLA2TOOLS_JAR" || ! -r "$TLA2TOOLS_JAR" ]]; then
    printf 'Cannot read %s\n' "$TLA2TOOLS_JAR" >&2
    exit 1
fi
jar=$(realpath "$TLA2TOOLS_JAR")
specs=$(cd "$(dirname "$0")/../specs" && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

# Check the exact configs passed to TLC. Dropping a property can leave every
# graph count unchanged. Ignore indentation and blank lines only.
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
        RetryFSM) generated=10713 distinct=1764 ;;
        RetryFSM_test) generated=289 distinct=72 ;;
        RetryJournal) generated=13713 distinct=857 ;;
        RetryJournal_test) generated=173601 distinct=5425 ;;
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
        # Losing all StartStep edges still leaves multiple AddRun states.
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
    cat "$dir/tlc.log" >&2
    printf 'Unexpected TLC outcome for %s (%s), exit %s\n' "$cfg" "$variant" "$status" >&2
    exit 1
}

mkdir "$work"/{baseline,accept-all,ignore-action,write-on-refusal}
cp "$specs"/{RetryFSM,RetryJournal,ResumeStateMachine}.tla "$work/baseline/"

# Re-enter Running on exhaustion. The primary and reduced configurations
# must both reach the attempt bound and reject that transition.
mkdir "$work"/{retry-exhausted,no-fairness}
fsm="$work/baseline/RetryFSM.tla"
sed '/error |-> "RetryExhausted"/s/state |-> "Failed"/state |-> "Running"/' \
    "$fsm" > "$work/retry-exhausted/RetryFSM.tla"
# With no fairness obligation a running step can stutter forever.
sed '/^Spec ==/s/ Fairness$/ TRUE/' "$fsm" > "$work/no-fairness/RetryFSM.tla"

journal="$work/baseline/RetryJournal.tla"
if [[ $(grep -Fc 'ELSE IF events[k] = e THEN' "$journal") != 1 ]]; then
    echo 'Expected one queued duplicate equality check in RetryJournal.tla' >&2
    exit 1
fi
sed 's/ELSE IF events\[k\] = e THEN/ELSE IF TRUE THEN/' "$journal" >"$work/accept-all/RetryJournal.tla"
sed 's/ELSE IF events\[k\] = e THEN/ELSE IF [events[k] EXCEPT !.action = e.action] = e THEN/' \
    "$journal" >"$work/ignore-action/RetryJournal.tla"

# Persist a Resumed record despite reporting an append failure. Keep the
# journal length guard so that TypeOK cannot mask the intended violation.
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
for cfg in RetryFSM RetryFSM_test; do
    check_model RetryFSM "$cfg" retry-exhausted NoDoubleRetryAfterExhaustion
done
check_model RetryFSM RetryFSM no-fairness EventuallyTerminalOrExhausted

# Project from the exact baseline and configuration snapshots already checked.
work=$(realpath "$work")
(
    cd "$specs/.."
    rustc --edition 2024 -Dwarnings verification/retry-journal-project.rs \
        -o "$work/retry-journal-project"
    TLA2TOOLS_JAR="$jar" "$work/retry-journal-project" "$work"
    cargo dst replay-retry "$work/projection/retry-journal-traces.txt" | tee "$work/replay.log"
    grep -Fxq 'RetryJournal replay passed 5296 transitions' "$work/replay.log"
)
