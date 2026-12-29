#!/usr/bin/env bash
set -euo pipefail
[[ $# -eq 0 || ( $# -eq 1 && $1 == --update-fixture ) ]] || { echo "Usage: $0 [--update-fixture]" >&2; exit 2; }
mode=${1:-check}
: "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
jar=$(realpath "$TLA2TOOLS_JAR")
[[ -f "$jar" && -r "$jar" ]] || { echo "Unreadable jar: $jar" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)
specs=$root/specs/tla
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

TLA2TOOLS_JAR="$jar" "$root/scripts/check-run-checkpoint-model.sh" "$@"
TLA2TOOLS_JAR="$jar" "$root/scripts/check-reduce-each-model.sh"
TLA2TOOLS_JAR="$jar" "$root/scripts/check-query-window.sh"
TLA2TOOLS_JAR="$jar" bash "$root/scripts/check-trace-pending.sh"
TLA2TOOLS_JAR="$jar" bash "$root/scripts/check-ipc-launch.sh" --model-only

check_model() (
    local name=$1 generated=$2 distinct=$3 fixture=${4:-} source=${5:-$specs}
    mkdir "$work/$name"
    cd "$work/$name"
    cp "$source/$name.tla" "$source/$name.cfg" .
    if [[ $name == CompletionRetry ]]; then cp "$source/CompletionWatermark.tla" .; fi
    awk 'NF {$1=$1; print}' "$name.cfg" > actual
    awk 'NF {$1=$1; print}' > expected
    diff -u expected actual
    local dump=()
    if [[ $name == ActionQueue ]]; then dump=(-dump dot,actionlabels graph.dot); fi
    java -XX:+UseParallelGC -Xmx384m -cp "$jar" tlc2.TLC \
        -workers 1 -seed 0 -fp 0 "${dump[@]}" -config "$name.cfg" "$name" > tlc.log || { tail -50 tlc.log >&2; exit 1; }
    grep -Fx 'Model checking completed. No error has been found.' tlc.log
    grep -Fx "$generated states generated, $distinct distinct states found, 0 states left on queue." tlc.log
    grep -F 'The depth of the complete state graph search is' tlc.log
    # A view is sound for action properties only, and TLC checks those without this line.
    if grep -Eq '^PROPERT(Y|IES)( |$)' expected && ! grep -q '^VIEW ' expected; then
        grep -F 'Finished checking temporal properties' tlc.log
    fi
    [[ -n $fixture ]] || exit 0
    if [[ $name == ActionQueue ]]; then
        python3 "$root/crates/vb_runtime/tests/action_queue_dst/emit.py" graph.dot > rows
    else
        awk -f "$root/scripts/tlc-replay-rows.awk" tlc.log | LC_ALL=C sort -u > rows
    fi
    if [[ $name == CompletionRetry ]]; then
        # Check the entire imported machine before staging the additional edges.
        grep -Fv '|retry|' rows > inherited
        base=vb_runtime/tests/fixtures/completion_watermark.txt
        if [[ $mode == --update-fixture ]]; then
            diff -u "$work/fixtures/$base" inherited
        else
            diff -u "$root/crates/$base" inherited
        fi
        grep -F '|retry|' rows > retry
        mv retry rows
    fi
    echo "$name: $(wc -l < rows) distinct replay rows"
    if [[ $mode == --update-fixture ]]; then
        mkdir -p "$work/fixtures/$(dirname "$fixture")"
        mv rows "$work/fixtures/$fixture"
    else
        diff -u "$root/crates/$fixture" rows
    fi
)

recovery_staging=()
if [[ $mode == --update-fixture ]]; then
    recovery_staging=(--stage-fixture "$work/fixtures")
fi
TLA2TOOLS_JAR="$jar" "$root/scripts/check-receipt-rollback.sh" "${recovery_staging[@]}"
TLA2TOOLS_JAR="$jar" "$root/scripts/check-scalar-barriers.sh" "${recovery_staging[@]}"
for runner in check-checkpoint-cleanup-model check-run-image-model check-checkpoint-stats; do
    TLA2TOOLS_JAR="$jar" bash "$root/scripts/$runner.sh" "${recovery_staging[@]}"
done

check_model EmptyPage 9 6 vb_runtime/tests/fixtures/empty_page.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK Retire
CFG
check_model QueryBounds 21 8 "" <<'CFG'
SPECIFICATION Spec
CONSTANTS
  MaxSetAside = 1
  MaxOutcomes = 1
  MaxTrace = 1
INVARIANT TypeOK
CFG
check_model CoreResume 7 4 vb_core/tests/fixtures/core_resume.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK Publication Journal
CFG
check_model CollectRestore 20 12 vb_runtime/tests/fixtures/collect_restore.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK Retained CountOnce Refusal
PROPERTY Progress
CFG
check_model FinishBudget 9 6 vb_runtime/tests/fixtures/finish_budget.txt <<'CFG'
SPECIFICATION Spec
INVARIANT TypeOK ExactFit Published
CFG

check_model AdmissionCleanup 24 20 vb_runtime/tests/fixtures/admission_cleanup.txt <<'CFG'
SPECIFICATION Spec
INVARIANT TypeOK Capacity OneCharge Returned CursorCustody
CFG

check_model AdmissionStock 72 48 vb_runtime/tests/fixtures/admission_stock.txt <<'CFG'
SPECIFICATION Spec
INVARIANT TypeOK Stock Ownership Counts
CFG

check_model SecretFrame 96 64 vb_runtime/tests/fixtures/secret_frame.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK PresenceFirst ExactBinding StopAtConflict
CFG

check_model BlobCustody 22 7 vb_storage/tests/fixtures/blob_custody.txt <<'CFG'
INIT Init
NEXT Next
INVARIANTS Stored DigestGuard Removed MissingRefused
CFG
check_model HeaderCommit 31 10 vb_storage/tests/fixtures/header_commit.txt <<'CFG'
INIT Init
NEXT Next
INVARIANTS Published RefusalAtomic
CFG

check_model InspectMailbox 28 9 vb_runtime/tests/fixtures/inspect_mailbox.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK LatestReply SingleTake
CFG

check_model EvidenceBuffer 1117 186 vb_runtime/tests/fixtures/evidence_buffer.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK Ordered FullIntact TakenOnce
CFG

check_model JournalReplay 201 134 vb_storage/tests/fixtures/journal_replay.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS ExactSuffix FullRefusal
CFG
check_model JournalSnapshot 160 38 vb_storage/tests/fixtures/journal_snapshot.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK Published Isolated RefusalAtomic
CFG

check_model SlotEmission 17 9 vb_runtime/tests/fixtures/slot_emission.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK DistinctWrites ReadOutcome
CFG

check_model GateLifecycle 152 122 vb_runtime/tests/fixtures/gate_lifecycle.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
  Cases = {"legacy_approve", "legacy_deny", "legacy_deny_atomic", "legacy_more", "legacy_delegate", "legacy_break", "legacy_timeout", "legacy_timeout_atomic", "legacy_bound_decision", "bound_approve", "bound_deny", "bound_deny_atomic", "bound_more", "bound_delegate", "bound_break", "bound_stale", "bound_legacy_decision", "bound_timeout", "bound_timeout_atomic", "bound_expired_decision", "bound_exact_deadline", "legacy_deny_budget", "legacy_timeout_budget", "bound_deny_budget", "bound_timeout_budget", "bound_approve_budget", "legacy_orphan", "bound_orphan", "legacy_duplicate", "bound_duplicate"}
INVARIANT TypeOK
INVARIANT PhaseCoherent
INVARIANT GateSafety
INVARIANT EndingIsJournaled
INVARIANT ApprovalMatchesTheGate
INVARIANT LateDecisionRefused
PROPERTY FiniteProgress
CFG

check_model SubmissionCommands 104 88 vb_runtime/tests/fixtures/submission_commands.txt <<'CFG'
SPECIFICATION Spec
INVARIANT TypeOK Accounting Publication
PROPERTY QueueDrains
CFG

check_model HttpBody 203 88 vb_http/tests/fixtures/http_body.txt <<'CFG'
SPECIFICATION Spec
CONSTANT Limit = 3
INVARIANT Safe
PROPERTIES RefusalAtomic Progress
CFG

check_model IpcHeader 594 396 vb_ipc/tests/fixtures/ipc_header.txt <<'CFG'
SPECIFICATION Spec
INVARIANT Safe
PROPERTY Progress
CFG

check_model AskCommit 160 128 vb_runtime/tests/fixtures/ask_commit.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK Atomic NoEarlyCommit
PROPERTY Progress
CFG

check_model ScalarDrive 92 62 vb_runtime/tests/fixtures/scalar_drive.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    Cases = {"ChooseBoth", "ChooseOtherwise", "ChooseNonBool", "ChooseSlotMissing", "ChooseSlotNonBool", "FinishMissing", "DivideByZero", "EvidenceZero", "Nop", "SetConst", "Copy", "CopyMissing", "EvalExpr", "BuildObject", "BuildList", "ChooseTrue", "ChooseFalse", "ChooseSlotTrue", "ChooseSlotFalse", "Jump", "Finish", "BudgetZero", "BudgetExact", "EvidenceCapacity", "EvidenceCapacityBelow", "EvidenceCapacityExact", "BuildListCapacity", "BuildListCapacityExact", "BuildObjectCapacity", "BuildObjectCapacityExact"}
INVARIANTS TypeOK NoOverspend NoPublicationOnFailure NoStartOnRefusal
PROPERTY Progress
CFG

check_model SuspendDrive 126 84 vb_runtime/tests/fixtures/suspend_drive.txt <<'CFG'
SPECIFICATION FairSpec
INVARIANTS
    TypeOK
    InputSnapshot
    RecordedCoherence
    InputShape
    NoEarlyEffects
    TicketConcrete
PROPERTY Progress
CFG

check_model LoopDrive 64 55 vb_runtime/tests/fixtures/loop_drive.txt <<'CFG'
SPECIFICATION FairSpec
CONSTANTS
    Cases = {"foreach_empty", "foreach_two", "foreach_limit", "reduce_empty", "reduce_two", "reduce_limit", "repeat_one", "repeat_two", "repeat_attempt"}
INVARIANTS
    TypeOK
    PCValid
    ProgressBound
    CursorAndAttemptBound
    ControlCoherence
    BodyPendingAtEntry
    EveryItemVisited
PROPERTY
    FiniteProgress
CFG

check_model ConcurrentLaneScope 64 52 vb_runtime/tests/fixtures/concurrent_lane_scope.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS Scoped Balanced Outcome
PROPERTY Progress
CFG

check_model ParallelDrive 55 48 vb_runtime/tests/fixtures/parallel_drive.txt <<'CFG'
SPECIFICATION Spec
INVARIANT TypeOK
INVARIANT LaneStateSafety
INVARIANT GroupResultSafety
INVARIANT BudgetMonotonic
PROPERTY Progress
CFG

check_model CollectDrive 37 34 vb_runtime/tests/fixtures/collect_drive.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS
    TypeOK
    SourcePreserved
    CollectCoherence
    CursorAccounting
    CollectStateValid
    TerminalHasNoCollectState
PROPERTIES
    FiniteProgress
CFG

check_model CoreSignal 27 21 vb_core/tests/fixtures/core_signal.txt <<'CFG'
SPECIFICATION Spec
INVARIANT Shape
PROPERTY Progress
CFG

check_model FrameReuse 40 28 vb_core/tests/fixtures/frame_reuse.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS
    TypeOK
    RefusalIsAtomic
    Ready
    ReusePreservesIdentity
    NewAllocationSucceeds
PROPERTY Progress
CFG

check_model FrameSlots 40 38 vb_core/tests/fixtures/frame_slots.txt <<'CFG'
SPECIFICATION Spec
INVARIANT TypeOK
INVARIANT Bounds
INVARIANT RefusalIdentity
INVARIANT CellTaintConsistency
PROPERTY Progress
CFG

check_model MemoryIngress 58 51 vb_ipc/tests/fixtures/memory_ingress.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    Capacity = 2
    MaxPayload = 2
INVARIANTS TypeOK Bounds Conservation RefusalAtomic
PROPERTY Progress
CFG

check_model FrameAccounting 30 27 vb_core/tests/fixtures/frame_accounting.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS Bounds Atomic LaneAccounting
PROPERTY Progress
CFG

check_model DriveBudget 72 60 vb_core/tests/fixtures/drive_budget.txt <<'CFG'
SPECIFICATION Spec
INVARIANT Accounting
PROPERTY Progress
CFG

check_model IpcDurability 884 786 workspace_tests/tests/fixtures/ipc_durability.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS Prefix SubmitAck CancelAck AtomicStop Recovery Restored
PROPERTY Progress
CFG

check_model IpcDispatch 312 234 vb_ipc/tests/fixtures/ipc_dispatch.txt <<'CFG'
SPECIFICATION Spec
INVARIANT TypeOK
INVARIANT RefusalNoOp
INVARIANT CancelDrains
INVARIANT SubmissionAdmission
INVARIANT ShutdownStops
INVARIANT AcceptedNamesARun
PROPERTY Progress
CFG

check_model ReactorLifecycle 47 37 vb_ipc/tests/fixtures/reactor_lifecycle.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    Cases = {"partial", "wouldblock", "complete", "drain", "peerclose", "expired", "deadline", "ordered", "writeoffset", "badmagic"}
INVARIANT TypeOK
INVARIANT ReactorSafety
INVARIANT SweepLeavesNoIdleClient
PROPERTY FiniteProgress
CHECK_DEADLOCK FALSE
CFG

check_model TerminalCommands 106 51 vb_runtime/tests/fixtures/terminal_commands.txt <<'CFG'
SPECIFICATION Spec
INVARIANT OneWinner StoppedStaysStopped
PROPERTY Publication Drain
CFG

check_model TaintLattice 4185 2790 vb_core/tests/fixtures/taint_operations.txt <<'CFG'
SPECIFICATION Spec
INVARIANT
    TypeOK
    AllLatticeLaws
    DiagonalCorrect
    SymmetricTable
    BottomIsIdentity
    ProjectionConsistent
    PairOutputDominatesInputs
    AppendOutputDominatesInputs
    SecretStaysSecret
    RefusalsAreReadOnly
PROPERTY
    TemporalResult
CFG

check_model RecoverCommand 30 24 vb_runtime/tests/fixtures/recover_command.txt <<'CFG'
SPECIFICATION Spec
INVARIANT TypeOK
INVARIANT OwnershipSafety
INVARIANT QueueSafety
INVARIANT SequencePreconditions
PROPERTY FiniteProgress
CFG

check_model ResumeBoundary 24 16 vb_runtime/tests/fixtures/resume_model.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    Cases = {"live-wait", "unarmed", "unarmed-append-refusal", "unarmed-drive-refusal", "already-running", "missing", "not-resumable", "gate-open"}
INVARIANTS
    TypeOK
    AcceptedWasAttempted
    ResumeGuardsPreserveState
    LiveSuspensionWritesNothing
    AppendRefusalRollsBackToResumable
    DriveFailureRollsBackToResumable
    RefusalPreservesAcceptedWrites
    DriveFailureKeepsResumedWrite
    SuccessfulResumeWritesInOrder
    StateEventsMatchOutcome
PROPERTIES
    ResumeEventuallyResponds
CHECK_DEADLOCK FALSE
CFG

check_model SharedQuota 84601 846 vb_runtime/tests/fixtures/shared_quota.txt <<'CFG'
SPECIFICATION FairSpec
CONSTANTS
    MaxUsage = 3
    MaxLimit = 3
INVARIANTS
    TypeOK
    NoQuotaOverdraft
PROPERTIES
    RefusalAtomicity
    NoNewDebt
    EventuallyReserved
CFG

check_model TerminalRollback 12 8 vb_runtime/tests/fixtures/terminal_rollback.tsv <<'CFG'
INIT Init
NEXT Next
INVARIANT Rollback
INVARIANT Emit
CFG
check_model TerminalCheckpointBatch 75 60 vb_storage/tests/fixtures/terminal_checkpoint_batch.txt <<'CFG'
INIT Init
NEXT Next
INVARIANT Atomic
CFG
check_model CarrierLoan 53 36 vb_storage/tests/fixtures/carrier_loan.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS Bounded FailClosed SingleUse
PROPERTY Progress
CFG
check_model ActionQueue 10361 3044 vb_runtime/tests/action_queue_dst/ActionQueue.trace <<'CFG'
SPECIFICATION Spec
CONSTANTS
    Capacities = {1, 2, 5}
    Tickets = 9
INVARIANTS NoSilentLoss Fifo Safety
PROPERTIES ExactReplies QueueDrains
CFG
check_model ActionRace 46 40 workspace_tests/tests/fixtures/action_race.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS Fifo
PROPERTIES OneCommit QueueDrains
CFG

check_model ActionBoundary 460 290 vb_runtime/tests/fixtures/action_boundary.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS
    TypeOK
    DispatchSafety
    DispatchBeforeCommit
    TerminalConsistency
    FenceGuardsOpenTicket
PROPERTY
    RefusalPreservesDurability
    RepeatedRefusalPreservesState
    EventuallyResolved
CFG

check_model JournalBeforeDispatch 81 70 vb_runtime/tests/fixtures/dispatch_cuts.txt <<'CFG'
SPECIFICATION Spec
CONSTANT MaxAttempt = 3
INVARIANTS TypeOK DispatchSafety
PROPERTIES CommitMonotone FiniteProgress
CFG

check_model PendingOutput 33 25 workspace_tests/tests/fixtures/pending_output.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK ColdSnapshot ExactProduct ResumeRefusal ReadOnly
CFG
check_model PendingTicket 991 55 vb_runtime/tests/fixtures/pending_ticket.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK SingleOwner ExactSettlement
CFG
check_model TicketAuthority 1800 1200 vb_runtime/tests/fixtures/ticket_authority.txt <<'CFG'
SPECIFICATION Spec
INVARIANT Authorized
PROPERTIES NoRetargeting Answered
CFG

check_model AttemptTracking 4701 2225 vb_runtime/tests/fixtures/attempt_tracking.txt <<'CFG'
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
    AttemptsOfACall
    PendingMatchesHistory
PROPERTY
    StalePreservesState
    CurrentCompletionAccepted
    OnlyANewCallStartsAgain
    HistoryFills
CFG

check_model HydrationEnvelope 504 270 vb_storage/tests/fixtures/hydration_envelope.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK Identity Integrity Materialization ExactReplay ReleasedOnce Published
CFG

check_model HydrationSeed 421 217 vb_storage/tests/fixtures/hydration_seed.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK StepRule SlotRule PcRule
CFG

check_model HydrationAccounting 73 40 vb_storage/tests/fixtures/hydration_accounting.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK InitialRows DuplicateFree TicketIdentity Capacity Settled
CFG

check_model HydrationSignals 456 64 vb_storage/tests/fixtures/hydration_signals.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK RefusalAtomic WaitRule AskRule TimeoutRule MissingTarget Unrelated
CFG

check_model RecoveryFrameHydration 61 46 vb_storage/tests/fixtures/frame_hydration.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    MaxStepCount = 3
    MaxSlotCount = 2
    MaxPendingActionCount = 2
    MaxSlotValue = 1
INVARIANTS
    SeedTypeInvariant
    FrameTypeInvariant
    TypeInvariant
    DuplicateFreeSteps
    DuplicateFreeSlots
    UnsupportedStateRejected
    PendingActionsRejected
    PcValidAfterHydration
    PcOutOfBoundsMeansErr
    PcObserved
    StepStateValid
    SlotValueValid
    StepStateMatch
    UnmentionedStepsPending
    SuspensionRejected
    SeedPcTracksHighestObserved
    SeedAndTailStatesAgree
    SeedAndTailSlotsAgree
    RawSeedHydrationIsRefused
    TailRejectsUnreconstructableState
    TailPcUsesFirstObserved
    FrameDimensionsMatchJournal
    FrameAccountingMatchesJournal
    TailStateReplayMatchesJournal
    UnknownTaintIsSecret
PROPERTIES
    EventualHistoryCompletion
CFG

check_model JournalDecode 572 411 vb_storage/tests/fixtures/journal_decode.txt <<'CFG'
SPECIFICATION Spec
INVARIANT Integrity
PROPERTY Progress
CFG

check_model JournalProjection 152 114 vb_storage/tests/fixtures/journal_projection.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK ProjectionPrefix RunOutcomeEndsTheRun ACheckpointKeepsTheEnding
PROPERTY Progress
CFG

check_model HandlerRearm 34 33 vb_runtime/tests/fixtures/handler_rearm.txt <<'CFG'
SPECIFICATION FairSpec
INVARIANT TypeOK
INVARIANT InputSnapshot
INVARIANT DecisionCorrectness
INVARIANT RefusalAtomicity
INVARIANT SuccessExactness
INVARIANT HandlerScopeRespected
INVARIANT RearmNeedsLoopEntryPC
INVARIANT RearmOnlyASettledLoop
PROPERTY Progress
CFG

check_model RetryGrant 5124 4612 vb_storage/tests/fixtures/retry_grant.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    MaxMask = 511
INVARIANT TypeOK
INVARIANT TrackerSafety
INVARIANT OutcomeCoherent
PROPERTY FiniteProgress
CFG

check_model OwnedDriveFailure 30 25 vb_runtime/tests/fixtures/owned_drive_failure.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS Rollback Retain Release
PROPERTY Progress
CFG
check_model OwnedActivation 28 26 vb_runtime/tests/fixtures/owned_activation.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS
    TypeOK
    ActivationSafety
    DriveCommitOrder
PROPERTIES
    RefusalPreservesState
    FiniteProgress
CONSTRAINT StateConstraint
CFG

check_model RegisteredDelivery 127 82 vb_runtime/tests/fixtures/registered_delivery.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    MaxCommands = 2
INVARIANTS
    TypeOK
    HistoryBounded
    CompletionState
    ColdCustody
    OutcomeHasItsEffect
    NoDuplicateEnvelope
PROPERTY
    RefusalPreservesDurability
    DoneAtMostOnce
    EventuallySettled
CONSTRAINT
    StateConstraint
CFG

check_model RecoveryReplay 22607 17927 vb_storage/tests/fixtures/recovery_replay.txt <<'CFG'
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
    Export
PROPERTY
    RecoveryReadOnly
    ReplayOrder
    RecoveryProgress
CFG

check_model ShardOwnership 688 261 vb_runtime/tests/fixtures/shard_ownership.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    RunId = {1, 2, 4}
    ShardId = {0, 1}
    QueueBound = 2
INVARIANTS
    TypeOK
    SingleOwner
    NoPendingTransferConflict
    QueueMembership
PROPERTIES
    RollbackFIFO
    TransferConsistency
    EventuallySettled
CFG

check_model TimerCustody 36 32 vb_runtime/tests/fixtures/timer_custody.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK Custody
PROPERTY FiniteProgress
CFG

check_model TimerGenerations 7373 2088 vb_runtime/tests/fixtures/timer_generations.txt <<'CFG'
SPECIFICATION Spec
CONSTANT Top = 3
VIEW State
INVARIANTS TypeOK OnlyLiveRunsHaveTimers RoomIsKept NoNumberReturns PickedNumbersStayLocal
CHECK_DEADLOCK FALSE
CFG

check_model admission_header_before_ack 19 15 vb_runtime/tests/fixtures/admission_ack.txt "$root/specs" <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK FailurePreventsAck AckRequiresPersistence LiveStateRequiresAdmission
PROPERTIES DuplicateSafety FailureEventuallyRejected SuccessEventuallyAcked FiniteProgress
CFG

check_model ShardScheduler 3710 1585 vb_runtime/tests/fixtures/shard_scheduler.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    ShardCount = 2
    RunId = {1, 2}
    Capacity = 2
    MaxAccepted = 5
INVARIANTS
    TypeOK
    QueueBounded
    Accounting
PROPERTIES
    Export
    TickSafety
    StopSafety
    TickAllProgress
    ShutdownProgress
CFG

check_model GateAuthorization 15360 7680 vb_runtime/tests/fixtures/gate_authorization.txt <<'CFG'
SPECIFICATION Spec
INVARIANT TypeOK
INVARIANT NoSelfApproval
INVARIANT AcceptIsEarned
INVARIANT RefusalHasItsCause
CFG

check_model LaneRearm 1452 726 vb_core/tests/fixtures/lane_rearm.txt <<'CFG'
SPECIFICATION Spec
CONSTANT Items = 3
INVARIANT TypeOK
INVARIANT OnlyUnhandledFailuresEndTheRun
INVARIANT NextItemStartsClean
INVARIANT EveryItemEnds
PROPERTY Progress
CFG

check_model ResumeWhileSuspended 35 28 vb_runtime/tests/fixtures/resume_while_suspended.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    Scenarios = {"wait-live", "wait-due-no-successor", "ask-validated", "ask-unvalidated", "action-live", "unarmed", "gate-open"}
INVARIANTS
    TypeOK
    AtMostOneLiveStep
    AcknowledgedAnswerAuthoritative
    LiveResumeJournalsNothing
PROPERTIES
    DueWaitConsumed
    AcknowledgedAnswerApplies
    Progress
CHECK_DEADLOCK FALSE
CFG

check_model StartupDiscovery 968 726 vb_storage/tests/fixtures/startup_discovery.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    MaxRows = 6
    Rule = "new"
INVARIANTS TypeOK HealthyRunsAreServed StopNamesNoRun EveryRunIsNamed
PROPERTY Progress
CFG

check_model ReplayHistory 129 110 vb_core/tests/fixtures/replay_history.txt <<'CFG'
SPECIFICATION Spec
INVARIANT ScalarHistory
INVARIANT RetryBound
INVARIANT LoopPath
INVARIANT PagesOwned
INVARIANT CursorOrder
INVARIANT AttemptBound
INVARIANT JoinBalance
INVARIANT LaneResults
INVARIANT TraceOrder
INVARIANT RearmAuthority
INVARIANT PrefixReceipts
INVARIANT HandlerAuthority
CFG

check_model RepeatActionOrder 30 23 velvet_ballistics/tests/fixtures/repeat_action_order.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS NoPhantomCall RealLoop Completes
PROPERTY Progress
CFG

check_model ReplayOrder 7826 4180 velvet_ballistics/tests/fixtures/replay_order.txt <<'CFG'
SPECIFICATION Spec
INVARIANT Agree
INVARIANT SchedulesReplay
INVARIANT OnlyTheLoopGoesBack
CFG

check_model DeliverySettlement 93 37 vb_runtime/tests/fixtures/delivery_settlement.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK DropWroteNothing EndedMeansOver OnlyALiveRunStops FinishedRunsHaveARow
PROPERTIES DeadRunsAreNotQueued QueueDrains
CFG

check_model ServeTurn 9 6 velvet_ballistics/tests/fixtures/serve_turn.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK FlushBoundary TickBetweenFlushes
CFG

check_model PrepareRuntime 9 4 velvet_ballistics/tests/fixtures/prepare_runtime.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK KeepAvailable OnlyRequestedAndPresent
CFG

check_model StartupIsolation 24938 13310 velvet_ballistics/tests/fixtures/startup_isolation.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS Runs = {r1, r2, r3} Places = 1 WaitLimit = 1 Rule = "new"
INVARIANTS TypeOK StopNamesNoRun HealthyRunsAreKept RefusedRunsAreNamed ExpiryHappensOnce SetAsideRunsAreUntouched OverdueRunsAreFailed
PROPERTIES Progress WaitingRunsGetIn
CFG

check_model ListenerAccept 2818 770 vb_ipc/tests/fixtures/listener_accept.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS Clients = 3 Faults = 2 Budget = 2
INVARIANTS TypeOK NothingForgotten StopsOnlyWhenBroken WaitsWhileRefused
PROPERTY Served
CFG

check_model FailureRouting 384 192 workspace_tests/tests/fixtures/failure_routing.txt <<'CFG'
SPECIFICATION Spec
INVARIANT TypeOK
INVARIANT OnlyUnhandledFailuresEndTheRun
INVARIANT ChargedForItsHistory
INVARIANT HandlerRunsOnFailureOnly
PROPERTY Completes
CFG

check_model TickTurns 633 346 vb_runtime/tests/fixtures/tick_turns.txt <<'CFG'
SPECIFICATION Spec
CONSTANT Patience = 8
INVARIANTS TypeOK GiveWayBound
PROPERTIES WorkConserving NoClassStarves
CFG

check_model ActionCalls 3069 1782 vb_runtime/tests/fixtures/action_calls.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    NewPasses = 2
    OldPasses = 3
    Attempts = 2
INVARIANT TypeOK
INVARIANT OneKeyOneCall
INVARIANT RetriesKeepTheirKey
INVARIANT TicketsAreCalls
INVARIANT CostIsDispatches
INVARIANT WithinThePlan
INVARIANT EveryCallStartsAtOne
INVARIANT EveryCallHasAllItsAttempts
PROPERTY CrashChangesNothing
CHECK_DEADLOCK FALSE
VIEW Seen
CFG

check_model LaneFrames 939 696 vb_core/tests/fixtures/lane_frames.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    Slots = {0, 1, 2}
INVARIANT TypeOK
INVARIANT LanesDoNotReachTheParent
INVARIANT SeparateSlotsAreAccepted
PROPERTY Ends
CHECK_DEADLOCK FALSE
CFG

check_model LoopLimits 1576 1218 vb_runtime/tests/fixtures/loop_limits.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    MaxPasses = 6
    MaxCost = 7
    Attempts = 4
    Ceiling = 5
INVARIANT TypeOK
INVARIANT HealthyRunsAreNotStopped
INVARIANT AcceptedPlansStayAccepted
INVARIANT ForeignRecordsBind
INVARIANT OlderRunsAreBounded
INVARIANT OneTicketPerPass
PROPERTY Ends
CHECK_DEADLOCK FALSE
CFG

check_model WaitDeadline 5130 2050 vb_runtime/tests/fixtures/wait_deadline.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    Full = {0, 1, 3}
    MaxStep = 2
INVARIANTS TypeOK DeadlineKept NeverPastFullLength
PROPERTIES Overdue Reached
CFG

check_model ShutdownDrain 372 291 vb_runtime/tests/fixtures/shutdown_drain.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS Room = 2 MaxCommands = 2
INVARIANTS TypeOK NoCommandIsLost NoRowIsLost AllRanWhenStopped
PROPERTY Stops
CFG

check_model ClientAdmission 21 14 vb_ipc/tests/fixtures/client_admission.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK RejectionRecorded Placement TokenOrder
CFG

check_model ConnectionLifecycle 7729 2696 vb_ipc/tests/fixtures/connection_lifecycle.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS Peers = {p1, p2, p3} Table = 2 Limit = 2
INVARIANTS TypeOK FrameBounded HeardBeforeDisplaced
PROPERTIES NobodyTurnedAway TakenIn AskPending
CFG

check_model ValueLedger 11731 2746 vb_runtime/tests/fixtures/value_ledger.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
  Runs = {1, 2, 3}
  Bound = 3
  Limit = 6
  Sizes = {1, 2}
INVARIANT TypeOK
INVARIANT MemoryFits
INVARIANT NoneLost
INVARIANT NothingLeaks
PROPERTY FailsAlone
PROPERTY InsertAccounting
PROPERTY Progress
CFG

check_model RetryAttemptRecovery 1073 784 vb_runtime/tests/fixtures/retry_attempt_recovery.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    Steps = 2
    Attempts = 3
    Crashes = 2
INVARIANTS
    TypeOK
    RecoveredIsLive
    NoStaleAttempt
    OneTicket
PROPERTY Progress
CFG

TLA2TOOLS_JAR="$jar" "$root/scripts/check-redrive-cuts.sh"
check_model OperatorIdentity 56 42 workspace_tests/tests/fixtures/operator_identity.txt <<'CFG'
INIT Init
NEXT Next
INVARIANT OnlyFailedIdentity
CFG
check_model InvocationReplay 44 22 workspace_tests/tests/fixtures/invocation_replay.txt <<'CFG'
INIT Init
NEXT Next
INVARIANTS OldCompletion LoopAuthority StaleReason
CFG

check_model RecoveryCuts 14197 14028 workspace_tests/tests/fixtures/recovery_cuts.txt <<'CFG'
SPECIFICATION Spec
CONSTANT Crashes = 2
INVARIANTS TypeOK EveryStepOnce OneTicketPerTry FencesGrow GateHolds SetAside FailureIsFollowed RecoveredIsLive
PROPERTY Ends
CHECK_DEADLOCK FALSE
CFG

check_model TerminalCommit 11414 6636 vb_runtime/tests/fixtures/terminal_commit.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    MaxFence = 3
    MaxCrashes = 2
INVARIANTS
    TypeOK
    FailedIsRetryable
    WithheldHasReason
    NoAbsentQuota
    RefusalKeepsRun
PROPERTIES
    FencesGrow
    FailureEnds
CFG

check_model TickRowBudget 18158 1732 vb_runtime/tests/fixtures/tick_row_budget.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    Cap = 14
    Worst = 6
    Trailer = 4
    MaxRoom = 19
    Work = 3
INVARIANTS
    TypeOK
    BatchFits
    BufferFits
PROPERTY
    Finishes
CHECK_DEADLOCK FALSE
CFG

check_model AdmissionPrefix 972 530 vb_runtime/tests/fixtures/admission_prefix.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK WhatIsWrittenIsRead ActivatedRunsRecover NoDoubtfulRow
CFG

check_model AskLifecycle 1426 1410 vb_runtime/tests/fixtures/ask_lifecycle.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK AnsweredIsSynced OneOutcome AcknowledgedAnswerIsSettled OpenAskStaysAnswerable
PROPERTIES LateAnswerIsHarmless DueAskSettles
CHECK_DEADLOCK FALSE
CFG

check_model DelayedRetry 1192 1189 vb_runtime/tests/fixtures/delayed_retry.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK AnsweredIsSynced OneTicketPerResolution FailuresAreWritten EveryDelayRunsOut ExpiredStaysDue GivesUpOnlyAtTheLimit EndsOnce ResultIsWrittenOnce
PROPERTIES RefusedChangesNothing DueRetryRuns
CHECK_DEADLOCK FALSE
CFG

check_model HandlerSchedule 1048 1048 vb_runtime/tests/fixtures/handler_schedule.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK AnsweredIsSynced HeldByItsRow HandedOverOnce ScheduleIsLed FailsOnlyOutOfRoom
PROPERTY Ends
CHECK_DEADLOCK FALSE
CFG

check_model EmergencyDeny 421 421 vb_runtime/tests/fixtures/emergency_deny.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK AllowedIsEarned EveryAnswerIsARow LatchHolds
CHECK_DEADLOCK FALSE
CFG

check_model JournalQueue 7307 6057 vb_storage/tests/fixtures/journal_queue.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK NothingLostOrDoubled GroupsAreWhole StrictRowsAreSynced StoppedIsDry ClosedStaysClosed
CHECK_DEADLOCK FALSE
CFG

check_model RunEpoch 2206 1089 vb_runtime/tests/fixtures/run_epoch.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK SchedulesAreRead EveryAttemptIsEarned AttemptsNeverFall
CFG

check_model RunIsolation 970 970 vb_runtime/tests/fixtures/run_isolation.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK OthersDoNotMatter AcceptedCommandIsServed
PROPERTY EveryCommandedRunEnds
CHECK_DEADLOCK FALSE
CFG

check_model EmptyTerminal 12 8 vb_runtime/tests/fixtures/empty_terminal.txt <<'CFG'
SPECIFICATION Spec
INVARIANT DurableOutcome
CFG

check_model RunSlots 3391 226 vb_runtime/tests/fixtures/run_slots.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS CheckoutExclusive CheckinLocal Publication RemovalLocal
CFG

check_model RunLifetime 356 276 vb_runtime/tests/fixtures/run_lifetime.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK OnlyAfterTheDeadline FailsOnce NoRunIsLost QuotaFollowsTheRun
PROPERTY OverdueRunEnds
CHECK_DEADLOCK FALSE
CFG

check_model ShutdownCustody 740 627 vb_runtime/tests/fixtures/shutdown_custody.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK CustodyOutlivesTheJournal DownMeansDown AcceptedCancelRan
PROPERTY StopReturns
CHECK_DEADLOCK FALSE
CFG

check_model StepState 5761 512 vb_core/tests/fixtures/step_state.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
    StepId = {1, 2, 3}
INVARIANTS
    TypeInvariant
    TerminalStateBlocksOutwardTransitions
    SucceededReentryOnlyToPending
    OpenStepCanFinish
CFG

check_model WriterLease 385 385 vb_storage/tests/fixtures/writer_lease.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK NoWriterAfterDoubt GenerationsRise WithinTable FreshIsHighest
CHECK_DEADLOCK FALSE
CFG

check_model DriveCommit 164 89 vb_runtime/tests/fixtures/drive_commit.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK SuspensionIsWritten AnsweredIsSynced EndsOnce BudgetHolds QuotaFollowsTheEnd ReadsWhatWasWritten
PROPERTIES RefusalChangesNothing Settles
CFG

check_model HandlerEntry 60 36 vb_runtime/tests/fixtures/handler_entry.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK LanesMatchThePlace HandlerKnowsTheFailure RestartChangesNothing
PROPERTY HandlerRuns
CFG

check_model EndedRuns 1526 1057 vb_runtime/tests/fixtures/ended_runs.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK NewestEndingsAreKnown OverMeansOver
CHECK_DEADLOCK FALSE
CFG

check_model CompletionWatermark 547 39 vb_runtime/tests/fixtures/completion_watermark.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK HandedOnInOrder NothingEarly NothingLate NothingLost WaitersAreReleased
CFG

check_model CompletionRetry 586 39 vb_runtime/tests/fixtures/completion_retry.txt <<'CFG'
SPECIFICATION RetrySpec
INVARIANTS TypeOK HandedOnInOrder NothingEarly NothingLate NothingLost WaitersAreReleased
CFG

check_model AdmissionCommit 1809 190 vb_storage/tests/fixtures/admission_commit.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK Together PromisesSurvive PromisesAreSynced
PROPERTY InputsNeverChange
CHECK_DEADLOCK FALSE
VIEW Seen
CFG

check_model WriteBatch 2282 400 vb_storage/tests/fixtures/write_batch.txt <<'CFG'
SPECIFICATION Spec
INVARIANT TypeOK
PROPERTIES OnlyACommitWrites SpoiledWritesNothing LastWordCounts FirstWriterWins
CHECK_DEADLOCK FALSE
VIEW Seen
CFG

check_model JournalCursor 4499 789 vb_runtime/tests/fixtures/journal_cursor.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK StrictIsSynced NothingTwice KnowsItsPlace AttemptsNeverFall
PROPERTIES RefusedChangesNothing ChargedIsWritten
CHECK_DEADLOCK FALSE
VIEW Seen
CFG

check_model SubmissionCommit 297 45 vb_storage/tests/fixtures/submission_commit.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS TypeOK RunIsWhole EveryNumberHasItsArtifact OneSubmission PromisesSurvive PromisesAreSynced
CHECK_DEADLOCK FALSE
VIEW Seen
CFG

# Planted bugs. Each line puts one known mistake into a copy of a model; the named
# property has to report it. A property that stays green proves nothing.
check_model JournalHistory 68 15 vb_storage/tests/fixtures/journal_history.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
  Limit = 6
  Serving = 2
  Ending = 2
INVARIANTS TypeOK NoHole OneStartReadsAll AlwaysEndable
PROPERTY Ends
CHECK_DEADLOCK FALSE
CFG

check_model GatePair 151 151 vb_runtime/tests/fixtures/gate_pair.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
  Gates = {7, 8}
  MaxAnswers = 3
INVARIANTS TypeOK DurableDecisionsStopNothing ActsWhenAllApproved OnlyOneAnswerSettles
CHECK_DEADLOCK FALSE
CFG

check_model ServerStartup 988 774 velvet_ballistics/tests/fixtures/server_startup.txt <<'CFG'
SPECIFICATION Spec
CONSTANTS
  Count = 2
  Places = 1
  MaxStarts = 3
INVARIANTS TypeOK SoundRunsAreKept NoRunIsStranded UnusableRunsAreNamed OneEnding
PROPERTY EverySoundRunEnds
CHECK_DEADLOCK FALSE
CFG

check_mutant() (
    local name=$1 property=$2 bug=$3 edit=$4 source=${5:-$specs} dir status=0
    dir=$(mktemp -d "$work/mutant-$name-XXXX")
    cp "$source/$name.cfg" "$dir/"
    if [[ $name == CompletionRetry ]]; then cp "$source/CompletionWatermark.tla" "$dir/"; fi
    sed "$edit" "$source/$name.tla" > "$dir/$name.tla"
    cd "$dir"
    if cmp -s "$source/$name.tla" "$name.tla"; then
        echo "$name: the planted bug no longer applies: $bug" >&2
        exit 1
    fi
    java -XX:+UseParallelGC -Xmx384m -cp "$jar" tlc2.TLC \
        -workers 1 -seed 0 -fp 0 -config "$name.cfg" "$name" > tlc.log 2>&1 || status=$?
    if [[ $status -ne 12 && $status -ne 13 ]] ||
        ! grep -Eq "^Error: (Invariant|Action property|Temporal property) $property (is|was) violated" tlc.log; then
        grep -v VBROW tlc.log | tail -40 >&2
        echo "$name: $property did not report: $bug (exit $status)" >&2
        exit 1
    fi
    echo "$name: $property reports: $bug"
)

check_model ReplayImage 335 228 vb_storage/tests/fixtures/replay_image.txt <<'CFG'
SPECIFICATION Spec
INVARIANTS NoReadmission RoundTrip FailClosed
CFG
check_mutant TerminalRollback Rollback 'refusal fails to restore the prior marker' "s/marker' = prior/marker' = FALSE/"
check_mutant TerminalCheckpointBatch Atomic 'terminal commit retains stale checkpoint' "s/IF appended' .* THEN FALSE ELSE retained/retained/"
check_mutant CarrierLoan FailClosed 'abandoned loan remains open' "s/open' = FALSE/open' = TRUE/"
check_mutant ActionQueue Fifo 'successful enqueue loses its ticket number' "s/Append(items, accepted')/Append(items, accepted)/"
check_mutant ActionRace Fifo 'late completion enters the queue' 's/stale == .*/stale == FALSE/'
check_mutant ActionRace Fifo 'queued cancel retires before tick' 's/owner # "Pending"/first = "Cancel"/'
check_mutant ReplayImage RoundTrip 'reject exact step budget' '/^Fits/s/<= 3/< 3/'
check_mutant ReplayImage RoundTrip 'drop pending work on restore' '/held.*IF Fits/s/THEN kind/THEN "Idle"/'
check_mutant ReplayImage FailClosed 'accept extra executed step' '/^Fits/s/<= 3/<= 4/'
check_mutant ReplayImage FailClosed 'ignore frame shape' '/fault .*notin Shape/s/fault/"Exact"/'
check_mutant ReplayImage FailClosed 'skip checkpoint integrity' '/fault .*notin Checkpoint/s/fault/"Exact"/'
check_mutant ReplayImage FailClosed 'skip suspension authority' '/fault .*notin Site/s/fault/"Exact"/'
check_mutant ReplayImage FailClosed 'skip action identity' '/fault .*notin Binding/s/fault/"Exact"/'
check_mutant ReplayImage NoReadmission 'reopen admission prefix' '/prefixClosed.* = Fits/s/= Fits/= FALSE/'
check_mutant CompletionRetry NothingLost 'keep uncommitted receipts after dropping pending slots' 's/= 1[.][.]boundary/= reported/'
check_mutant FrameAccounting LaneAccounting 'limit write lost' 's/!\.limit = n/!.limit = @/'
check_mutant FrameAccounting LaneAccounting 'admission does not reserve lanes' 's/!\.active = @ + n/!.active = @/'
check_mutant FrameAccounting LaneAccounting 'departure does not release lanes' 's/!\.active = @ - n/!.active = @/'
check_mutant ConcurrentLaneScope Scoped 'enter loses the enclosing lane' 's/saved\x27 = active/saved\x27 = "none"/'
check_mutant ConcurrentLaneScope Balanced 'error leaks the active lane' 's/active\x27 = saved/active\x27 = IF result = "error" THEN active ELSE saved/'
check_mutant DriveBudget Accounting 'grant does not consume budget' 's/THEN remaining - 1 ELSE/THEN remaining ELSE/'
check_mutant CollectRestore Retained 'finalization leaves the collector live' 's/(op\x27 # "Finish")/TRUE/'
check_mutant CollectRestore CountOnce 'restore loses the page count' 's/pages\x27 = 1/pages\x27 = 0/'
check_mutant CollectRestore Refusal 'accept a mismatched page' 's/{"Duplicate", "Finish"}/{"Duplicate", "Finish", "WrongPage"}/'
check_mutant CollectRestore Progress 'restore cycles without reaching a successor' 's/op\x27 = "Restore"/op\x27 = "Seed"/;s/live\x27 = TRUE/live\x27 = FALSE/'
check_mutant OwnedDriveFailure Release 'an unowned run leaks its quota' 's/IF Owned THEN cost ELSE 3/cost/'
check_mutant OwnedDriveFailure Release 'an unowned run leaks its sequence' 's/IF Owned THEN seq ELSE 0/seq/'
check_mutant OwnedDriveFailure Retain 'a checked-out run loses its quota' 's/IF Owned THEN cost/IF held THEN cost/'
check_mutant CoreResume Publication 'completion skips the output' "s/value' = 99/value' = 0/"
check_mutant CoreResume Journal 'failure returns a completion' "s/event' = \"Failed\"/event' = \"Completed\"/"
check_mutant EmptyPage Retire 'accept an early empty page' '/IF seed = "Early" THEN.*result/s/IF seed = "Early"/IF FALSE/'
check_mutant FinishBudget ExactFit 'refuse an exact fit' 's/1 + 1 <= limit/1 + 1 < limit/'
check_mutant FinishBudget Published 'publish without a row' "s/ended' = (rows' = 1)/ended' = TRUE/"
check_mutant AdmissionCleanup Capacity 'shrink with unreserved owner' "s/IF owned THEN cap ELSE 1/1/"
check_mutant AdmissionCleanup OneCharge 'refused charge leaks' "/^Refuse/s/cost' = cost/cost' = 2/"
check_mutant AdmissionCleanup Returned 'orphan keeps charge' "s/IF owned THEN cost ELSE 0/cost/"
check_mutant AdmissionCleanup CursorCustody 'drive loses owned cursor' "/cursor' = IF/s/ ~owned/ TRUE/"
check_mutant AdmissionStock Stock 'take does not consume capacity' "/idle' = IF/s/n - 1/n/"
check_mutant AdmissionStock Stock 'return loses idle frame' "s/idle' = cache + 1/idle' = cache/"
check_mutant AdmissionStock Ownership 'check-in keeps ownership' "s/left' = 0/left' = n/"
check_mutant AdmissionStock Counts 'dequeue drops duplicates' "/^Dequeue/s/n - 1/0/"
check_mutant PendingOutput ExactProduct 'ignore the scheduled output slot' 's/^SlotMatches == .*/SlotMatches == TRUE/'
check_mutant PendingOutput ExactProduct 'observe a different pending ticket' 's/THEN journal.ticket ELSE 0/THEN 3 - journal.ticket ELSE 0/'
check_mutant PendingOutput ResumeRefusal 'resume bypasses pending_actions refusal' 's/THEN "Skipped" ELSE "pending_actions"/THEN "Skipped" ELSE "Skipped"/'
check_mutant PendingOutput ColdSnapshot 'reopen forgets the ticket' "s/snapshot' = journal/snapshot' = [journal EXCEPT !.ticket = 0]/"
check_mutant PendingOutput ReadOnly 'recovery rewrites the recorded output' "s/journal' = journal/journal' = [journal EXCEPT !.output = 3 - @]/"
check_mutant PendingOutput ReadOnly 'recovery installs the pending ticket' "s/installed' = installed/installed' = journal.ticket/"
check_mutant PendingTicket SingleOwner 'accept a second schedule' 's/o = "Schedule" \/\\ slot # 0/FALSE/'
check_mutant PendingTicket SingleOwner 'lose scheduled ticket' 's/slot = 0 -> t/slot = 0 -> 0/'
check_mutant PendingTicket ExactSettlement 'clear an unrelated ticket' 's/t = slot -> 0/TRUE -> 0/'
check_mutant PendingTicket ExactSettlement 'retain a completed ticket' 's/t = slot -> 0/t = slot -> slot/'
check_mutant ServeTurn FlushBoundary 'skip final batch' 's/OTHER -> 65/OTHER -> 64/'
check_mutant ServeTurn TickBetweenFlushes 'tick despite first refusal' 's/THEN 1 ELSE 0/THEN 0 ELSE 0/'
check_mutant PrepareRuntime KeepAvailable 'forget earlier workflow names' 's/installed \\cup ({name}/({name}/'
check_mutant PrepareRuntime OnlyRequestedAndPresent 'install absent requirements' 's/({name} \\cap {"present"})/{name}/'
check_mutant ClientAdmission RejectionRecorded 'rejection is not counted' \
    "s/rejected' = 1/rejected' = 0/"
check_mutant ClientAdmission RejectionRecorded 'registration error is lost' \
    "s/error' = reason/error' = \"None\"/"
check_mutant ClientAdmission Placement 'failed registration restores a displaced client' \
    '/displaced.* = IF/s/THEN 1/THEN (IF fault = "Ok" THEN 1 ELSE 0)/'
check_mutant ClientAdmission TokenOrder 'poll failure refunds the consumed token' \
    '/advanced.* = IF/s/fault = "Overflow"/fault # "Ok"/'
check_mutant ConnectionLifecycle AskPending 'one frame marks every peer pending' \
    's/asked EXCEPT !\[p\] = TRUE/q \\in Peers |-> TRUE/'
check_mutant ValueLedger InsertAccounting 'a stored entry is charged one unit regardless of size' \
    's/@ + size/@ + 1/'
check_mutant SecretFrame PresenceFirst 'missing second name still initializes inputs' \
    's/start == availability = "Present"/start == TRUE/'
check_mutant SecretFrame ExactBinding 'new second binding loses its secret taint' \
    's/THEN "Secret" ELSE b/THEN "Clean" ELSE b/'
check_mutant SecretFrame StopAtConflict 'overwrite a conflicting second input' \
    's/proceed \/\\ b = "Empty"/proceed/'

check_mutant BlobCustody Stored 'drop successful insertion' \
    's/THEN 1 ELSE present/THEN 0 ELSE present/'
check_mutant BlobCustody DigestGuard 'accept a forged digest' \
    's/THEN "Mismatch"/THEN "Ok"/'
check_mutant BlobCustody Removed 'report removal without deleting' \
    "s/present' = 0$/present' = present/"
check_mutant BlobCustody MissingRefused 'acknowledge missing digest' \
    's/THEN "Missing"/THEN "Ok"/'
check_mutant HeaderCommit Published 'acknowledge without publishing the new header' \
    's/THEN request. ELSE row/THEN row ELSE row/'
check_mutant HeaderCommit RefusalAtomic 'clear the previous header on invalid run' \
    's/ELSE row$/ELSE 0/'
check_mutant InspectMailbox LatestReply 'keep the earlier snapshot' "s/pending' = c/pending' = pending/"
check_mutant InspectMailbox SingleTake 'return the same reply twice' "s/pending' = 0/pending' = pending/"
check_mutant EvidenceBuffer Ordered 'prepend instead of appending' 's/ELSE rows \\o k/ELSE k \\o rows/'
check_mutant EvidenceBuffer FullIntact 'discard rows on refusal' 's/THEN rows ELSE/THEN "" ELSE/'
check_mutant EvidenceBuffer TakenOnce 'retain drained rows' "s/rows' = \"\"/rows' = rows/"
check_mutant JournalReplay ExactSuffix 'accept a tail from another run' \
    's/c \\notin {"F","G"}/TRUE/'
check_mutant JournalReplay ExactSuffix 'skip a row after the snapshot' \
    's/Number(c) = count + 2/Number(c) >= count + 2/'
check_mutant JournalReplay FullRefusal 'trust an unverified admission' \
    's/path # "Pinned"/path = "Accepted"/'
check_mutant JournalReplay FullRefusal 'ignore the missing action schedule' \
    's/ELSE IF abi = "Required"/ELSE IF FALSE/'
check_mutant JournalSnapshot Published 'lose the committed snapshot on restart' 's/!\[k\] = p/![k] = 0/'
check_mutant JournalSnapshot Isolated 'truncate the other key on update' 's/\[durable EXCEPT/[<<0,0>> EXCEPT/'
check_mutant JournalSnapshot RefusalAtomic 'clear the old row before refusing' 's/THEN durable ELSE/THEN [durable EXCEPT ![k] = 0] ELSE/'
check_mutant SlotEmission DistinctWrites 'repeat the aliased output' 's/IF r = "distinct" THEN "B" ELSE ""/IF r = "distinct" THEN "B" ELSE IF ok THEN "A" ELSE ""/'
check_mutant SlotEmission ReadOutcome 'forget a missing slot' 's/THEN 0 ELSE 1/THEN 0 ELSE 0/'
check_mutant GateAuthorization AcceptIsEarned 'approval without the required role' \
    's/IF ~roleMatches THEN "WrongRole"/IF FALSE THEN "WrongRole"/'
check_mutant GateAuthorization AcceptIsEarned 'evidence is never required' \
    's/ELSE IF EvidenceRequired \/\\ ~evidenceShown THEN "EvidenceNotShown"//'
check_mutant GateLifecycle EndingIsJournaled 'a denied gate never journals RunFailed' \
    '/CurrentOp = "Deny" ->/,/CurrentOp = "MoreEvidence" ->/s/writes \\o "DF"/writes \\o "D"/'
check_mutant GateLifecycle ApprovalMatchesTheGate 'approve ignores the binding' \
    's/^\( *\/\\ IF \)(kind = "Bound" \/\\ ~bindingOk)$/\1(FALSE)/'
check_mutant GateLifecycle LateDecisionRefused 'a late decision reports success' \
    's/\[\] op = "ExpiredApprove" -> "DecisionAfterTimeout"/[] op = "ExpiredApprove" -> "Ok"/'
check_mutant HandlerRearm HandlerScopeRespected 'a handler outside the loop counts' \
    's/handler <= failed \\\/ handler > Control/handler <= failed/'
check_mutant HandlerRearm RearmNeedsLoopEntryPC 'the program counter is not checked' \
    's/^    \/\\ pcValue = Body$/    \/\\ TRUE/'
check_mutant JournalProjection RunOutcomeEndsTheRun 'RunFailedEvent no longer ends the run' \
    's/^\(TerminalVariants == .*\), "RunFailedEvent"}/\1}/'
check_mutant LoopDrive EveryItemVisited 'the last item is skipped' \
    's/pc = 2 \/\\ cursor < 2/pc = 2 \/\\ cursor < 1/'
check_mutant HydrationEnvelope Identity 'ignore output slot identity' '/^Check/,/^Complete/s/{"Output", "Fence"}/{"Fence"}/'
check_mutant HydrationEnvelope Integrity 'accept forged payload digest' '/^Check/s/, "Digest"//'
check_mutant HydrationEnvelope Materialization 'accept a trailing byte' '/a = "Suffix"/s/"Decode"/"Ok"/'
check_mutant HydrationEnvelope Materialization 'accept an out-of-range slot' '/a = "Outside"/s/-> "Outside"/-> "Ok"/'
check_mutant HydrationEnvelope ExactReplay 'ignore changed taint' '/THEN "Ok" ELSE "Conflict"/s/= "Repeat"/ # "ChangedValue"/'
check_mutant HydrationEnvelope ExactReplay 'ignore changed payload' '/THEN "Ok" ELSE "Conflict"/s/= "Repeat"/ # "ChangedTaint"/'
check_mutant HydrationEnvelope ReleasedOnce 'release a lane on invalid evidence' '/THEN 0 ELSE live/s/ELSE live/ELSE 0/'
check_mutant HydrationEnvelope Published 'lose the original payload' '/THEN .* = input/s/= input/= "Null"/'
check_mutant HydrationEnvelope Published 'clear secret taint' '/THEN .* = input/s/= label/= "Clean"/'
check_mutant HydrationSeed StepRule 'accept one-past-end step' '/ELSE "StepRefused"/s/< 2/<= 2/'
check_mutant HydrationSeed StepRule 'reopen a cancelled step' '/^CanRun/s/"Asking"/"Asking", "Cancelled"/'
check_mutant HydrationSeed StepRule 'skip the running bridge from waiting' '/^CanRun/s/"Waiting", //'
check_mutant HydrationSeed StepRule 'failed transition changes the mark' '/^Step ==/,/^Slot ==/s/ELSE source/ELSE "Failed"/'
check_mutant HydrationSeed SlotRule 'accept a slot outside the frame' '/ELSE "SlotRefused"/s/< Width/<= Width/'
check_mutant HydrationSeed SlotRule 'drop taint when publishing a value' '/^Slot ==/,/^Pc ==/s/THEN wanted./THEN "Clean"/'
check_mutant HydrationSeed SlotRule 'publish a refused slot' '/^Slot ==/,/^Pc ==/s/ELSE "Unchanged"/ELSE "Secret"/'
check_mutant HydrationSeed PcRule 'move PC one past the last step' '/ELSE "PcRefused"/s/< 2/<= 2/'
check_mutant HydrationSeed PcRule 'reset PC on refusal' '/^Pc ==/,/^Apply ==/s/ELSE source/ELSE "0"/'
check_mutant HydrationAccounting DuplicateFree 'duplicate refused at capacity' '/^Verdict/s/-> "Ok"/-> IF live = limit THEN "Full" ELSE "Ok"/'
check_mutant HydrationAccounting TicketIdentity 'changed fence misreported as capacity' '/WrongSchedule" ->/s/"Divergent"/"Full"/'
check_mutant HydrationAccounting TicketIdentity 'wrong completion releases a lane' '/WrongComplete" ->/s/"Mismatch"/"Ok"/'
check_mutant HydrationAccounting InitialRows 'missing ticket is treated as full' '/evidence # "Held"/s/"Missing"/"Full"/'
check_mutant HydrationAccounting Capacity 'legacy schedule loses the second lane' '/live >= limit/s@live >= limit@(live >= limit \\/ (a = "Legacy" /\\ live = 1))@'
check_mutant HydrationAccounting Settled 'legacy failure leaks the lane' '/THEN live + 1/s/ELSE live - 1/ELSE IF a = "Fail" THEN live ELSE live - 1/'
check_mutant HydrationAccounting Settled 'completion loses evidence' '/a = "Complete" -> "Done"/s/"Done"/"None"/'
check_mutant HydrationAccounting InitialRows 'count the first accepted row twice' '/executed + 1/s/executed + 1/executed + 2/'
check_mutant HydrationSignals WaitRule 'wait cannot start from pending' '/a = "Wait" -> IF/s/Ready(s)/s/'
check_mutant HydrationSignals AskRule 'ask replaces a live wait' '/a = "Ask" -> IF/s/"Asking"}/"Asking", "Waiting"}/'
check_mutant HydrationSignals TimeoutRule 'timeout succeeds instead of failing' '/^Target/s/"Failed"/"Succeeded"/'
check_mutant HydrationSignals TimeoutRule 'timeout reopens a terminal step' '/OTHER -> IF s/s/THEN TimeoutError/THEN "Executed"/'
check_mutant HydrationSignals MissingTarget 'bad step loses read failure' '/BadWait"} -> ReadError/s/ReadError/WaitError/'
check_mutant HydrationSignals MissingTarget 'timeout ignores missing step' '/a = "BadTimeout"/s/TimeoutError/"NotApplicable"/'
check_mutant HydrationSignals RefusalAtomic 'refusal changes a step' '/THEN Target/s/ELSE mark/ELSE "Running"/'
check_mutant HydrationSignals Unrelated 'unrelated event counts as a signal' '/CASE a = "Other"/s/"NotApplicable"/"Executed"/'
check_mutant RecoveryFrameHydration UnknownTaintIsSecret 'an unknown taint is restored as Clean' \
    's/\(IF old.present THEN old.taint\|IF previous_slot.present THEN previous_slot.taint\) ELSE "Secret"/\1 ELSE "Clean"/'
check_mutant ReplayHistory ScalarHistory "copy loses secret" 's/Put(2,2,s\[1\])/Put(2,2,"cT")/'
check_mutant ReplayHistory RetryBound "retry once too often" 's/THEN 1 ELSE 2,1,/THEN 1 ELSE 1,1,/'
check_mutant ReplayHistory LoopPath "skip collect body" 's/p = 1 -> Go(2)/p = 1 -> Go(3)/'
check_mutant ReplayHistory PagesOwned "keep exhausted cursor" 's/!.page = 0/!.page = 2/'
check_mutant ReplayHistory CursorOrder "repeat first item" 's/Item(i)\]/Item(1)]/'
check_mutant ReplayHistory AttemptBound "drop final increment" 's/Put(3,1,"c8589934594")/Put(3,1,"c8589934593")/'
check_mutant ReplayHistory JoinBalance "release only one branch" 's/!.flight = @ - 2/!.flight = @ - 1/'
check_mutant ReplayHistory LaneResults "ignore first success" 's/IF program = "First"/IF FALSE/'
check_mutant ReplayHistory TraceOrder "repeat first lane" '/s\[3\] = "s\[\]" ->/s/Item(2)/Item(1)/'
check_mutant ReplayHistory RearmAuthority "rearm without owner" 's/"PS" -> Refuse/"PS" -> [x EXCEPT !.marks = "PP"]/'
check_mutant ReplayHistory PrefixReceipts "charge the unresolved wait" 's/tick = 3 -> x/tick = 3 -> Go(3)/'
check_mutant ReplayHistory HandlerAuthority "leak abandoned reservation" 's/!.flight = @-1/!.flight = @/'
check_mutant RepeatActionOrder NoPhantomCall 'a success with no check start permits another call' \
    's/IF settled \/\\ ~crossed THEN/IF settled \/\\ ~crossed \/\\ ~forged THEN/'
check_mutant RepeatActionOrder RealLoop 'a real back edge never rearms the action' \
    's/crossed\x27 = TRUE/crossed\x27 = FALSE/'
check_mutant ReplayOrder SchedulesReplay 'the plan loses its back edge' \
    's/\[\] s = 4 -> {2, 5}/[] s = 4 -> {5}/'
check_mutant RecoveryInventory BoundarySafe 'a missing ask boundary is not reported' \
    's/+ 2 \* Bit((ask .*$/+ 0/'
check_mutant IpcDispatch AcceptedNamesARun 'a cancel of an unknown run is accepted' \
    's/scenario = "unknown" -> "RuntimeErrorRunNotFound"/scenario = "unknown" -> "AcceptedRun:41"/'
check_mutant StepState OpenStepCanFinish 'a waiting step can never run again' \
    's/\[\] source = "Waiting"  -> {"Running"}/[] source = "Waiting"  -> {}/'
check_mutant AskLifecycle AnsweredIsSynced 'a tick answers before the sync of its rows' \
    "s/safe' = rows'/safe' = rows/"
check_mutant AskLifecycle OneOutcome 'an answer queued before the timeout is applied after it' \
    '/^ServeAnswer/,/^ServeTimer/s/IF run = "Asking"/IF TRUE/'
check_mutant AskLifecycle DueAskSettles 'a due ask is never served' \
    "s/ServeAnswer \\\\\/ ServeTimer \\\\\/ ServeNothing/ServeAnswer \\\\\/ (queued = 0 \/\\\\ UNCHANGED <<run, queued, due, rows>> \/\\\\ reply' = \"Ok\")/"
check_mutant AskLifecycle LateAnswerIsHarmless 'an answer that came too late over the socket is an error' \
    "s/reply' = (IF door = \"told\" THEN \"Closed\" ELSE \"Ok\")/reply' = \"Closed\"/"
check_mutant AskLifecycle AcknowledgedAnswerIsSettled 'an answer that is served at the deadline is dropped' \
    '/^ServeAnswer/,/^ServeTimer/s/IF run = "Asking"/IF run = "Asking" \/\\ ~due/'
check_mutant ActionBoundary FenceGuardsOpenTicket 'the token of a run that ended stays' \
    "s/\/\\\\ fence' = refuse \/\\\\ UNCHANGED retries/\/\\\\ fence' = fence \/\\\\ UNCHANGED retries/"
check_mutant ActionBoundary DispatchBeforeCommit 'a ticket is handed out without its row' \
    's/IF refuse THEN header ELSE header \\o "S",/header,/'
check_mutant ActionBoundary TerminalConsistency 'a failed run has no retry checkpoint' \
    's/IF success THEN "C" ELSE "FK"/IF success THEN "C" ELSE "F"/'
check_mutant ActionBoundary DispatchSafety 'a refused outcome drops the ticket' \
    "s/pending' = refuse \/\\\\ fence/pending' = FALSE \/\\\\ fence/"
check_mutant RegisteredDelivery DoneAtMostOnce 'a restart does an action that was already decided' \
    "/^LostService ==/,/^Service ==/s/\/\\\\ UNCHANGED <<authority, receipt, effects>>/\/\\\\ effects' = (IF op = \"Barred\" THEN 1 ELSE effects) \/\\\\ UNCHANGED <<authority, receipt>>/"
check_mutant RegisteredDelivery OutcomeHasItsEffect 'a missing receipt completes the action' \
    '/^LostService ==/,/^Service ==/s/\[\] op = "Cancel" -> journal/[] op = "Missing" -> Append(journal, "ActionCompletedEnvelope") [] op = "Cancel" -> journal/'
check_mutant TimerCustody Custody 'a command for a stale timer is queued' \
    's/^Deliver(token) == IF token # Generation(2) THEN/Deliver(token) == IF FALSE THEN/'
check_mutant TimerGenerations NoNumberReturns 'a dropped timer leaves no floor' \
    's/^Gone(r) == LET after == Retired(own, r, gen\[r\])/Gone(r) == LET after == <<own, shared>>/'
check_mutant TimerGenerations NoNumberReturns 'a shutdown forgets the numbers it dropped' \
    "s/shared' = Max(shared, Highest)/UNCHANGED shared/"
check_mutant TimerGenerations PickedNumbersStayLocal 'a picked number raises the floor of every run' \
    's/raised == IF after\[1\]\[r\] > 0 \\\/ picked THEN/raised == IF after[1][r] > 0 THEN/'
check_mutant TimerGenerations RoomIsKept 'a third run gets a floor of its own' \
    's/IF full \/\\ \\A s \\in Runs \\ {r} : kept\[s\] > 0/IF FALSE/'
check_mutant TimerGenerations OnlyLiveRunsHaveTimers 'a cancelled run keeps its timer' \
    "s/^Swap == .*/Swap == \/\\\\ reply' = \"Ok\" \/\\\\ UNCHANGED <<gen, own, shared>> \/\\\\ other' = 5 - other/"
check_mutant HandlerSchedule AnsweredIsSynced 'a batch is answered before its sync' \
    "s/safe' = rows'/safe' = rows/"
check_mutant HandlerSchedule HandedOverOnce 'a second drive starts the handler again' \
    's/^Handed == \[rows EXCEPT !.started = 1/Handed == [rows EXCEPT !.started = @ + 1/'
check_mutant HandlerSchedule HeldByItsRow 'a refused schedule leaves its ticket or timer' \
    "s/reply' = \"Refused\"\$/reply' = \"Refused\" \/\\\\ held' = TRUE/; s/UNCHANGED <<held, rows, ended>>/UNCHANGED <<rows, ended>>/"
check_mutant HandlerSchedule ScheduleIsLed 'the schedule is written without the start of its step' \
    's/!.started = 1, !.deadline/!.deadline/'
check_mutant HandlerSchedule FailsOnlyOutOfRoom 'a restart after a resume does not find the handler' \
    "s/^Drive == \/\\\\ Owed .*/Drive == \/\\\\ Owed \/\\\\ up' = TRUE \/\\\\ reply' = \"Ok\" \/\\\\ IF ~up \/\\\\ Times(\"refuse\") = 2 THEN held' = FALSE \/\\\\ ended' = \"Failed\" \/\\\\ rows' = [rows EXCEPT !.failed = 1] ELSE held' = TRUE \/\\\\ rows' = Handed \/\\\\ ended' = ended/"
check_mutant HandlerSchedule Ends 'a refused run is never driven again' \
    's/WF_vars(Drive \\\/ Reopen)/WF_vars(Reopen)/'
check_mutant ShardOwnership RollbackFIFO 'abort reverses a two-entry source' \
    "s|queues' = queues$|queues' = [queues EXCEPT ![i] = IF Len(@) = 2 THEN <<@[2],@[1]>> ELSE @]|"
check_mutant EmptyTerminal DurableOutcome 'a refused append ends the run' 's/IF room THEN "ended" ELSE "map"/"ended"/'
check_mutant RunSlots CheckoutExclusive 'replace the owner at capacity' 's/IF held = 0 THEN r ELSE held/r/'
check_mutant RunSlots CheckinLocal 'clear the other checkout' 's/IF held = r THEN 0 ELSE held/0/'
check_mutant RunSlots Publication 'publish after refusal' 's/IF result < 4 THEN v ELSE value/v/'
check_mutant RunSlots RemovalLocal 'remove a different key' 's/IF key = r THEN 0 ELSE key/0/'
check_mutant RunLifetime NoRunIsLost 'a refused RunFailed row loses the run' \
    "/^RefusedTick/,/^\$/s/UNCHANGED <<budget, clock, place, /place' = \"Absent\" \\/\\\\ UNCHANGED <<budget, clock, /"
check_mutant RunLifetime OnlyAfterTheDeadline 'a run ends at its deadline, not after it' \
    's/^Overdue == .*/Overdue == place = "Live" \/\\ clock >= 1/'
check_mutant ShutdownCustody CustodyOutlivesTheJournal 'a stop goes on after a failed flush' \
    's/THEN UNCHANGED custody \/\\ End("Journal", "Up")/THEN UNCHANGED custody \/\\ Go("Quota0")/'
check_mutant ShutdownCustody AcceptedCancelRan 'closing a shard drops its queued cancel' \
    "s/IF queued\[s\] = 0\$/IF TRUE/; s/THEN UNCHANGED <<live, timer, quota, queued, refused, backlog>> \/\\\\ Go(next)/THEN queued' = [queued EXCEPT ![s] = 0] \/\\\\ UNCHANGED <<live, timer, quota, refused, backlog>> \/\\\\ Go(next)/"
check_mutant RunIsolation OthersDoNotMatter 'a cancel stops every run of the shard' \
    's/THEN \[state EXCEPT !\[command.run\] = Outcome(command.kind)\]/THEN [r \\in Runs |-> IF r = command.run \\\/ command.kind = "cancel" THEN Outcome(command.kind) ELSE state[r]]/'
check_mutant JournalQueue NothingLostOrDoubled 'a refused commit drops the group it tried to write' \
    "s/UNCHANGED <<pending, disk, safe, closed>>/pending' = Tail(pending) \/\\\\ UNCHANGED <<disk, safe, closed>>/"
check_mutant JournalQueue StrictRowsAreSynced 'only the first row of a batch decides whether it is synced' \
    's/durable \\\/ \\E i \\in DOMAIN batch : batch\[i\].strict/durable \\\/ batch[1].strict/'
check_mutant JournalQueue ClosedStaysClosed 'the queue accepts rows after a stop' \
    's/IF closed THEN reply/IF FALSE THEN reply/'
check_mutant RunEpoch EveryAttemptIsEarned 'a checkpoint opens the next attempt without a failure before it' \
    's/s.failed \/\\ n = s.now + 1/n = s.now + 1/'
check_mutant EmergencyDeny LatchHolds 'a restart forgets the latch' \
    "s/latch' = (latch \\\\\/ op/latch' = ((latch \/\\\\ op # \"restart\") \\\\\/ op/"
check_mutant AdmissionPrefix ActivatedRunsRecover 'activation takes an admission row after the origin' \
    's/^Activate(r, kind) == .*/Activate(r, kind) == IF ~r.ok \\\/ kind = "S" THEN Refuse(r) ELSE IF kind \\in {"C", "T"} \\ r.seen THEN [r EXCEPT !.seen = @ \\cup {kind}] ELSE Common(r, kind)/'
check_mutant WriterLease NoWriterAfterDoubt 'giving a lease back clears the doubt about its run' \
    "s/seated' = (IF r \\\\in doubt THEN seated ELSE/seated' = (IF FALSE THEN seated ELSE/"
check_mutant DelayedRetry AnsweredIsSynced 'a batch is answered before its sync' \
    "s/safe' = rows'/safe' = rows/"
check_mutant DelayedRetry RefusedChangesNothing 'a refused retry batch counts as an attempt' \
    "s/\/\\\\ UNCHANGED <<phase, attempt, due, rows>> \/\\\\ Step(op)/\/\\\\ attempt' = 2 \/\\\\ UNCHANGED <<phase, due, rows>> \/\\\\ Step(op)/"
check_mutant DelayedRetry EveryDelayRunsOut 'a restart fires the timer early' \
    "s/^Crash == \/\\\\ Calm \/\\\\ Times(\"crash\") = 0 \/\\\\ due' = due/Crash == \/\\\\ Calm \/\\\\ Times(\"crash\") = 0 \/\\\\ due' = (phase = \"Waiting\")/"
check_mutant DelayedRetry ExpiredStaysDue 'a restart forgets that the timer was due' \
    "s/due' = due\$/due' = FALSE/"
check_mutant DelayedRetry OneTicketPerResolution 'a late report issues another ticket' \
    "s/reply' = \"Late\" \/\\\\ UNCHANGED <<phase, attempt, due, rows>>/reply' = \"Late\" \/\\\\ rows' = [rows EXCEPT !.A = @ + 1] \/\\\\ UNCHANGED <<phase, attempt, due>>/"
check_mutant DelayedRetry GivesUpOnlyAtTheLimit 'the last attempt is never made' \
    's/CASE attempt = MaxAttempts ->/CASE attempt >= MaxAttempts - 1 ->/'
check_mutant DelayedRetry GivesUpOnlyAtTheLimit 'a restart after a resume does not find the step behind the action' \
    "s/IF phase = \"Done\" THEN phase' = \"Finished\" \/\\\\ rows' = \[safe EXCEPT !.S = @ + 1\]/IF phase = \"Done\" THEN phase' = \"Failed\" \/\\\\ rows' = (IF Pokes > 0 \/\\\\ wait THEN [safe EXCEPT !.F = @ + 1] ELSE [rows EXCEPT !.S = @ + 1])/"
check_mutant DelayedRetry FailuresAreWritten 'a delayed retry is journaled without the failure before it' \
    's/!.X = @ + 1, !.T = @ + 1/!.T = @ + 1/'
check_mutant DelayedRetry OneTicketPerResolution 'an immediate retry writes no ticket' \
    's/!.X = @ + 1, !.A = @ + 1/!.X = @ + 1/'
check_mutant DelayedRetry EndsOnce 'a run that ended is resumed to a second end' \
    "s/^Resume == \/\\\\ phase = \"Done\" \/\\\\ reply' = \"Ok\" \/\\\\ phase' = \"Finished\"/Resume == \/\\\\ phase = \"Done\" \/\\\\ reply' = \"Ok\" \/\\\\ phase' = phase/"
check_mutant DelayedRetry ResultIsWrittenOnce 'a resume completes the action again' \
    's/\[rows EXCEPT !.S = @ + 1\] \/\\ UNCHANGED <<attempt, due>> \/\\ Step("resume")/[rows EXCEPT !.O = @ + 1, !.S = @ + 1] \/\\ UNCHANGED <<attempt, due>> \/\\ Step("resume")/'
check_mutant WaitDeadline DeadlineKept 'a restart waits the full length again' \
    's/ELSE Min(RowLeft + 1, full)/ELSE full/'
check_mutant WaitDeadline NeverPastFullLength 'a clock set back makes a retry wait longer' \
    's/^Armed == IF ~dated THEN full/Armed == IF ~dated THEN full ELSE IF kind = "Retry" THEN Max(RowLeft, 0) + 1/; s/arm \\in 0..Length/arm \\in 0..(Length + 3)/'
check_mutant WaitDeadline NeverPastFullLength 'a clock set back makes the wait longer' \
    's/ELSE Min(RowLeft + 1, full)/ELSE RowLeft + 1/; s/arm \\in 0..Length/arm \\in 0..(Length + 3)/'
check_mutant ActionCalls OneKeyOneCall 'the key of a handler call leaves out its step' \
    's/^Key(form, s, q) == .*/Key(form, s, q) == <<"step", 0, q>>/'
check_mutant ActionCalls CostIsDispatches 'a retry costs nothing' \
    "s/\/\\\\ cost' = cost + 1/\/\\\\ cost' = (IF SameCall(row, Last(journal)) THEN cost ELSE cost + 1)/"
check_mutant ActionCalls TicketsAreCalls 'a retry counts as another ticket' \
    "s/    \/\\\\ UNCHANGED <<seq, step, tickets>>/    \/\\\\ UNCHANGED <<seq, step>> \/\\\\ tickets' = tickets + 1/"
check_mutant ActionCalls OneKeyOneCall 'a retry after an upgrade makes a key of its own' \
    's/Out(\[Last(journal) EXCEPT !.attempt = @ + 1\])/Out(Row(step, seq, reached[step] + 1, "new", Key("new", step, seq)))/'
check_mutant ActionCalls CrashChangesNothing 'a restart fires a retry that is not due' \
    '/^Crash ==/,/^Upgrade/s/UNCHANGED <<release, phase>>/UNCHANGED release \/\\ phase'"'"' = "Acting"/'
check_mutant ActionCalls EveryCallStartsAtOne 'a pass goes on with the attempts of the one before it' \
    's/IF release = "new" \\\/ reached\[s\] = 0 THEN 1/IF reached[s] = 0 THEN 1/'
check_mutant ActionCalls EveryCallHasAllItsAttempts 'the second pass is given up behind its first failure' \
    's/IF reached\[step\] < Attempts THEN/IF reached[step] < Attempts \/\\ (pass = 1 \\\/ release = "old") THEN/'
check_mutant AttemptTracking AttemptsOfACall 'a new call goes on with the attempts of the one before it' \
    's/LET ticket == Schedule(run, step, action, requested_attempt)/LET ticket == Schedule(run, step, action, IF latest_attempt[<<run, step>>] = 0 THEN 1 ELSE latest_attempt[<<run, step>>])/'
check_mutant LaneFrames LanesDoNotReachTheParent 'a lane may write the output of its group' \
    's/{before, output, after} = {}/{before, after} = {}/'
check_mutant LoopLimits HealthyRunsAreNotStopped 'an older record binds a loop to one ticket' \
    's/^Limit == .*/Limit == record/'
check_mutant LoopLimits ForeignRecordsBind 'any record is raised to the plan' \
    's/^Limit == .*/Limit == Plan/'
check_mutant LoopLimits AcceptedPlansStayAccepted 'the passes of a loop refuse its plan' \
    's/^Refused == .*/Refused == passes * Attempts > Ceiling/'
check_mutant LoopLimits OlderRunsAreBounded 'the passes of a loop are not cut at the ceiling' \
    's/^Cut(n) == .*/Cut(n) == n/'

check_mutant DriveCommit SuspensionIsWritten 'a refused schedule leaves its timer armed' \
    "/^Refuse ==/,/^Crash/s/UNCHANGED <<stop, budget, rows, safe, up, memory, reader>>/timer' = Among(Batch(stop, budget), {\"L\"}) \/\\\\ UNCHANGED <<stop, budget, rows, safe, up, place, question, ticket, quota, reader>>/"
check_mutant DriveCommit AnsweredIsSynced 'the end of a run is answered before its sync' \
    "s/safe' = rows'/safe' = (IF stop = \"finish\" THEN rows ELSE rows')/"
check_mutant DriveCommit SuspensionIsWritten 'a ticket is handed out before the sync of its row' \
    "s/safe' = rows'/safe' = (IF \"A\" \\\\in {rows'[i] : i \\\\in DOMAIN rows'} THEN rows ELSE rows')/"
check_mutant DriveCommit EndsOnce 'a finish over the budget is written in front of the failure' \
    's/^Failure(s) == IF s = "finish" THEN <<"F">>/Failure(s) == IF s = "finish" THEN <<"R", "F">>/'
check_mutant DriveCommit BudgetHolds 'the evidence of the tick stays in front of the failure' \
    's/^Batch(s, b) == IF b = "over" THEN Failure(s)/Batch(s, b) == IF b = "over" THEN <<"E">> \\o Failure(s)/'
check_mutant DriveCommit QuotaFollowsTheEnd 'a finished run keeps its quota' \
    "s/quota' = (Placed(r) # \"gone\")/quota' = ~Among(r, {\"F\"})/"
check_mutant DriveCommit ReadsWhatWasWritten 'the reader accepts a second end' \
    's/r\[i\] = "E"$/r[i] \\in {"E", "R"}/'
check_mutant DriveCommit RefusalChangesNothing 'a refused drive takes the run out of the shard' \
    "/^Refuse ==/,/^Crash/s/UNCHANGED <<stop, budget, rows, safe, up, memory, reader>>/place' = \"gone\" \/\\\\ UNCHANGED <<stop, budget, rows, safe, up, timer, question, ticket, quota, reader>>/"
check_mutant HandlerEntry LanesMatchThePlace 'a handler behind the block keeps the lanes' \
    's/THEN lanes - Lanes ELSE lanes/THEN lanes ELSE lanes/'
check_mutant HandlerEntry HandlerKnowsTheFailure 'the error slot names the handler' \
    "/^Enter ==/,/^Crash/s/slot' = (IF named THEN ToString(failed)/slot' = (IF named THEN ToString(handler)/"
check_mutant HandlerEntry RestartChangesNothing 'a restart charges the failed action a step' \
    "/^Recover ==/,/^Next/s/IF row = \"StepFailed\" THEN 1 ELSE 0/1/"
check_mutant HandlerEntry LanesMatchThePlace 'a restart inside the block forgets the lanes' \
    "/^Recover ==/,/^Next/s/IF InBlock(pc') THEN Lanes ELSE 0/0/"
check_mutant EndedRuns NewestEndingsAreKnown 'a full table drops the newest run' \
    's/THEN Tail(table) ELSE table/THEN <<Head(table)>> ELSE table/'
check_mutant EndedRuns OverMeansOver 'a run that starts again stays in the table' \
    "s/table' = SelectSeq(table, LAMBDA other : other # r)/UNCHANGED table/"

check_mutant CompletionWatermark NothingLate 'only the reported number is handed on' \
    's/^    ELSE LET next == Reach(pending \\cup {n}) IN/    ELSE LET next == IF n = boundary + 1 THEN n ELSE boundary IN/'
check_mutant CompletionWatermark NothingEarly 'a completion raises the watermark over a gap' \
    's/^    ELSE LET next == Reach(pending \\cup {n}) IN/    ELSE LET next == n IN/'
check_mutant CompletionWatermark NothingLost 'a full table drops the completion and says nothing' \
    "s/THEN Refused(op, \"Full\")\$/THEN reported' = reported \\\\cup {n} \/\\\\ UNCHANGED <<boundary, pending, waiters, drained>>/"
check_mutant CompletionWatermark WaitersAreReleased 'a waiter stays after its completion' \
    "s/waiters' = {w \\\\in waiters : w > next}/waiters' = waiters/"

check_mutant AdmissionCommit Together 'the inputs go to the disk before the rows' \
    "s/^Write(batch, strict) == \/\\\\ file' = Append(file, batch)/Write(batch, strict) == \/\\\\ file' = file \\\\o <<SubSeq(batch, 1, 1), SubSeq(batch, 2, Len(batch))>>/"
check_mutant AdmissionCommit PromisesAreSynced 'a strict batch is answered before the sync' \
    "s/synced' = (IF strict THEN Len(file') ELSE synced)/synced' = synced/"
check_mutant AdmissionCommit PromisesSurvive 'a power loss takes a batch that was synced' \
    "/^Lose(n) ==/,/^Next/{s/ - synced//; s/UNCHANGED <<synced, promised>>/synced' = (IF synced > Len(file') THEN Len(file') ELSE synced) \/\\\\ UNCHANGED promised/}"
check_mutant AdmissionCommit InputsNeverChange 'a flush writes over the inputs of the first writer' \
    's/IF Blocked THEN Keep("Mismatch")/IF FALSE THEN Keep("Mismatch")/'
check_mutant WriteBatch OnlyACommitWrites 'a blob is written when it is staged' \
    "s/ELSE Keep(\"Ok\") \/\\\\ staged' = Append(staged, op)/ELSE reply' = \"Ok\" \/\\\\ UNCHANGED others \/\\\\ disk' = [disk EXCEPT !.blob = TRUE] \/\\\\ staged' = Append(staged, op)/"
check_mutant WriteBatch SpoiledWritesNothing 'a spoiled batch is still written' \
    's/IF spoiled THEN Keep("Aborted")/IF FALSE THEN Keep("Aborted")/'
check_mutant WriteBatch LastWordCounts 'a removal always wins over an entry of the same batch' \
    's/-> \[d EXCEPT !.index = TRUE\]/-> IF Count("unindex") = 1 THEN d ELSE [d EXCEPT !.index = TRUE]/'
check_mutant WriteBatch FirstWriterWins 'a commit does not look for the event again' \
    '/^Commit ==/,/^Refuse/s/ELSE IF Count("event") = 1 \/\\ disk.event THEN/ELSE IF FALSE THEN/'

check_mutant JournalCursor NothingTwice 'a full journal keeps the row of the batch that fits' \
    "s/Capacity THEN Keep(\"Full\")/Capacity THEN reply' = \"Full\" \/\\\\ rows' = Append(rows, attempt) \/\\\\ UNCHANGED <<flushed, safe, cursor, attempt, charged, written>>/"
check_mutant JournalCursor StrictIsSynced 'a strict batch of several rows is not synced' \
    "s/IF kind = \"strict\" THEN Len(rows') ELSE safe/IF kind = \"strict\" \/\\\\ count = 1 THEN Len(rows') ELSE safe/"
check_mutant JournalCursor KnowsItsPlace 'a batch moves the cursor by one' \
    "s/cursor' = cursor + count/cursor' = cursor + 1/"
check_mutant JournalCursor AttemptsNeverFall 'a new shard goes on in the first attempt' \
    "s/attempt' = rows\[Len(rows)\]/attempt' = 1/"
check_mutant JournalCursor RefusedChangesNothing 'a command over the budget is charged' \
    "s/(Keep(\"Over\") \/\\\\ Step/(reply' = \"Over\" \/\\\\ charged' = charged + 1 \/\\\\ UNCHANGED <<rows, flushed, safe, cursor, attempt, written>> \/\\\\ Step/"
check_mutant JournalCursor ChargedIsWritten 'a command is charged for its first row only' \
    "s/charged' = charged + cost/charged' = charged + (IF cost = 0 THEN 0 ELSE 1)/"
check_mutant JournalQueue StoppedIsDry 'a stop reports success with rows left in the queue' \
    "/^Stop(op, durable) ==/,/^RefusedStop/s/pending' = <<>> \/\\\\ disk' = disk + Sum(pending)/UNCHANGED <<pending, disk>>/; s/safe' = Dry(pending, disk, safe, durable)/UNCHANGED safe/"

check_mutant SubmissionCommit RunIsWhole 'the header of a run is written on its own' \
    's/ELSE Write(op, Run(policy), policy = "strict")/ELSE Write(op, {"H"}, policy = "strict")/'
check_mutant SubmissionCommit EveryNumberHasItsArtifact 'an artifact is stored without its number' \
    's/Write("artifact-plain", {"N", "C"}, FALSE)/Write("artifact-plain", {"C"}, FALSE)/'
check_mutant SubmissionCommit OneSubmission 'a second submission of a run is stored too' \
    's/^Submit(op, policy) == IF Has(file, "H") > 0 THEN/Submit(op, policy) == IF FALSE THEN/'
check_mutant SubmissionCommit PromisesSurvive 'a power loss takes a batch that was synced' \
    "/^Lose ==/,/^Next/{s/Len(file) > synced/file # <<>>/; s/UNCHANGED <<synced, promised>>/synced' = (IF synced > Len(file') THEN Len(file') ELSE synced) \/\\\\ UNCHANGED promised/}"
check_mutant SubmissionCommit PromisesAreSynced 'a strict submission is answered before the sync' \
    "s/synced' = (IF strict THEN Len(file') ELSE synced)/synced' = synced/"

check_mutant TerminalCommands Publication 'a stop is journaled before the run can be taken out' \
    's/(IF owner \\in Live THEN io/(IF owner \\in Live \\cup Crowded THEN io/'
check_mutant TerminalCommands StoppedStaysStopped 'a restart takes a stopped run in again' \
    "s/owner' = (IF history = <<>> THEN owner ELSE \"Missing\")/owner' = (IF history = <<>> THEN owner ELSE \"Timer\")/"
check_mutant TerminalCommands OneWinner 'a refused stop is still written' \
    's/written == IF commit THEN offered ELSE <<>>/written == offered/'

check_mutant OperatorIdentity OnlyFailedIdentity 'an approved reset can change the ABI' \
    's/fault # "abi"/TRUE/'
check_mutant OperatorIdentity OnlyFailedIdentity 'operator restarts a finished invocation' \
    's/phase = "failed"/TRUE/'
check_mutant OperatorIdentity OnlyFailedIdentity 'skip a run epoch' \
    's/Schedule.epoch = Prior.epoch + 1/Schedule.epoch > Prior.epoch/'
check_mutant OperatorIdentity OnlyFailedIdentity 'confuse invocation order with consecutive journal positions' \
    's/Schedule.sequence > Prior.sequence/Schedule.sequence = Prior.sequence + 1/'
check_mutant InvocationReplay OldCompletion 'the old completion row no longer resolves the invocation' \
    's/(completed \\\/ n = 1)/completed/'
check_mutant InvocationReplay LoopAuthority 'renew a call without an adjacent start' \
    's/== adjacent \/\\ crossed/== crossed/'
check_mutant InvocationReplay LoopAuthority 'renew a call without a loop backedge' \
    's/== adjacent \/\\ crossed/== adjacent/'
check_mutant InvocationReplay LoopAuthority 'allow the previous call sequence' \
    's/crossed \/\\ later$/crossed/'
check_mutant InvocationReplay StaleReason 'report the action number for a previous run' \
    's/IF epoch > 1 THEN epoch ELSE attempt/attempt/'
check_mutant InvocationReplay StaleReason 'report the run number for an earlier action' \
    's/IF epoch > 1 THEN epoch ELSE attempt/epoch/'
check_mutant RecoveryCuts RecoveredIsLive 'a failure that the handler took is charged as a step' \
    's/charge |-> n("U") + settled - FinalsOf(j) +/charge |-> n("U") + settled +/'
check_mutant RecoveryCuts SetAside 'the last failure of a retried action looks like a retry that is owed' \
    's/^    s # <<>> .*$/    s # <<>> \/\\ s[Len(s)].k = "X" \/\\ Tries(c) > 1/'
check_mutant RecoveryCuts OneTicketPerTry 'a restart dispatches the pending action again' \
    's/ELSE journal'"'"' = rows \/\\ run'"'"' = s$/ELSE journal'"'"' = (IF s.hold = "Ticket" THEN Append(rows, LastTicketOf(rows)) ELSE rows) \/\\ run'"'"' = s/'
check_mutant RecoveryCuts FencesGrow 'a restart counts its fences from the start' \
    's/LET s == RebuildOf(case, rows) IN/LET s == [RebuildOf(case, rows) EXCEPT !.fence = IF run.hold = "None" \/\\ run.settled \\in 1..(Passes(case) - 1) THEN 0 ELSE @] IN/'
check_mutant RecoveryCuts EveryStepOnce 'a resume repeats the step before the refused batch' \
    's/^Resume == .*/Resume == \/\\ up \/\\ stuck \/\\ Free(run) \/\\ Commit("resume", <<Row("R", 0, 0)>> \\o Units(IF case[1] = "line" THEN 1 ELSE 0), run)/'
check_mutant RecoveryCuts EveryStepOnce 'a plain step is left out of every run' \
    's/^Turn(c) == (CASE c\[1\] = "loop" -> 3/Turn(c) == (CASE c[1] = "loop" -> 2/'
check_mutant RecoveryCuts EveryStepOnce 'a group that was given up runs its steps' \
    's/^GivenUp(c, routed) == .*/GivenUp(c, routed) == 0/'
check_mutant RecoveryCuts GateHolds 'a restart forgets the open gate' \
    's/LET s == RebuildOf(case, rows) IN/LET s == [RebuildOf(case, rows) EXCEPT !.gate = FALSE] IN/'
check_mutant RecoveryCuts RecoveredIsLive 'a restart loses the last result' \
    's/LET s == RebuildOf(case, rows) IN/LET s == [RebuildOf(case, rows) EXCEPT !.out = 0] IN/'
check_mutant RecoveryCuts RecoveredIsLive 'a handler behind the group keeps its lanes' \
    's/ELSE IF s.routed > 0 \\\/ units >=/ELSE IF units >=/'
check_mutant RecoveryCuts FailureIsFollowed 'the failure of an action is written before the start of its handler' \
    's/IF Handled THEN Commit(op, <<Row("X", run.try, 0)>>, Routed)/IF Handled THEN Either(op, <<Row("X", run.try, 0)>>, Routed)/'
check_mutant RecoveryCuts Ends 'a refused batch leaves the run without a drive' \
    's/^Default == Done \\\/ Answer \\\/ Expire \\\/ Go \\\/ Resume \\\/ Approve/Default == Done \\\/ Answer \\\/ Expire \\\/ Go \\\/ Approve/'
check_mutant RecoveryCuts RecoveredIsLive 'the question that a retried run repeats is charged twice' \
    's/\[Failed(run) EXCEPT !.charge = @ - 1\]/Failed(run)/'

check_mutant JournalHistory NoHole 'a row behind a hole is taken' \
    's/\[\] seq \\notin rows \/\\ seq > 0 \/\\ seq - 1 \\notin rows -> "Gap"//; s/(seq = 0 \\\/ seq - 1 \\in rows)/TRUE/'
check_mutant JournalHistory OneStartReadsAll 'a history grows beyond what a start reads' \
    's/seq >= Limit -> "Full"/FALSE -> "Full"/'
check_mutant JournalHistory AlwaysEndable 'a run is served until its history has no room for its ending' \
    's/^MayServe == .*/MayServe == Held < Limit + 3/'
check_mutant GatePair ActsWhenAllApproved 'one approval resumes a run that another gate holds' \
    's/^ResumeRefused(left, wanted) ==.*/ResumeRefused(left, wanted) == FALSE/'
check_mutant ServerStartup SoundRunsAreKept 'a run fills its history and is set aside by the next start' \
    's/^AtTheLimit(r) == "O"/AtTheLimit(r) == "B"/'
check_mutant ServerStartup SoundRunsAreKept 'a full engine sets a sound run aside' \
    's/\[\] store\[next\] \\in {"L", "E"} \/\\ Cardinality(Active) >= Places -> "w"/[] store[next] \\in {"L", "E"} \/\\ Cardinality(Active) >= Places -> "s"/'
check_mutant StartupDiscovery HealthyRunsAreServed 'a retried run counts as over' \
    's/^Over(k) == .*/Over(k) == k \\in {"F", "G", "R", "X", "N"}/'
check_mutant StartupDiscovery EveryRunIsNamed 'a failed run with a retry checkpoint counts as live' \
    's/^Over(k) == .*/Over(k) == k \\in {"F", "G", "X"}/'
check_mutant StartupIsolation OverdueRunsAreFailed 'an overdue run is skipped without a word' \
    's/\[\] o = "Expired" -> "FailRun"/[] o = "Expired" -> "Next"/'
check_mutant StartupIsolation SetAsideRunsAreUntouched 'a refusal that changed the run sets it aside' \
    's/^    \/\\ kind'"'"' = IF step = "FailRun" THEN/    \/\\ kind'"'"' = IF step \\in {"FailRun", "SetAside"} THEN/'
check_mutant ReactorLifecycle SweepLeavesNoIdleClient 'a client is kept at the exact deadline' \
    's/^Overdue == .*/Overdue == now - lastActivity > IdleLimit/'
check_mutant JournalProjection RunOutcomeEndsTheRun 'an answer completes a run without Finish' \
    's/v = "RunFinished" -> "Completed"/v \\in {"RunFinished", "RunAnswered"} -> "Completed"/'
check_mutant JournalProjection ACheckpointKeepsTheEnding 'a retry checkpoint makes a failed run active' \
    's/"SuspensionDeadlineEvent", "RetryCheckpoint"}/"SuspensionDeadlineEvent"}/'

if [[ $mode == --update-fixture ]]; then
    cp -R "$work/fixtures/." "$root/crates/"
fi
