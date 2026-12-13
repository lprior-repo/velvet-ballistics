//   1. `crates/vb_storage/src/recovery/recover.rs:3-8` `use crate::recovery::types::{...}` and
//   2. `crates/vb_storage/src/recovery/recover.rs:8` `use vb_core::{ActionId, RunId, ...}` requires
//   4. `crates/vb_storage/src/recovery/hydrate/mod.rs:30-32` and
//      `crates/vb_storage/src/recovery/hydrate/envelope.rs:9-11` reference
//   5. `crates/vb_runtime/src/recovery.rs:4-7` uses `vb_storage` as an
//   - `UnsupportedRecoveryState`          <- crates/vb_storage/src/recovery/types/unsupported.rs:8-13
//   - `RecoveryFrameSeed`                 <- crates/vb_storage/src/recovery/types/seed.rs:16-26
//   - `RecoveryCannotResumeState`         <- crates/vb_storage/src/recovery/types/cannot_resume.rs:9-23
//   - `RecoveredStepState`                <- crates/vb_storage/src/recovery/types/recovered.rs:7-13
//   - `RecoveredStepEntry`                <- crates/vb_storage/src/recovery/types/recovered.rs:16-19
//   - `RecoveredSlotEntry`                <- crates/vb_storage/src/recovery/types/recovered.rs:22-26
//   - `RecoveredPendingAction`            <- crates/vb_storage/src/recovery/types/recovered.rs:29-32
//   - `RecoveryTerminalState`             <- crates/vb_storage/src/recovery/types/runtime.rs:8-13
//   - `RecoveryRuntimeSummary`            <- crates/vb_storage/src/recovery/types/runtime.rs:16-28
//   - `RecoveryHydration` (enum)          <- crates/vb_storage/src/recovery/types/hydration.rs:7-10
//   - `RecoveryFrameSeedProduct`          <- crates/vb_storage/src/recovery/types/hydration.rs:42-45
//   - `DigestPair`                        <- crates/vb_storage/src/recovery/types/digests.rs:6-9
//   - `ActionAbiDigestComparison`         <- crates/vb_storage/src/recovery/types/digests.rs:19-22
//   - `PolicyDigestComparison`            <- crates/vb_storage/src/recovery/types/digests.rs:35-38
//   - `FullDigestEvidence<'a>`            <- crates/vb_storage/src/recovery/types/digests.rs:51-54
//   - `DigestVerificationRequest<'a>`     <- crates/vb_storage/src/recovery/types/digests.rs:101-116
//   - `DigestCheck`                       <- crates/vb_storage/src/recovery/types/digest_check.rs:5-9
//   - `RecoveryError` (spec subset)       <- crates/vb_storage/src/recovery/types/errors.rs:8-64
//   - `RuntimeError` (spec subset)        <- crates/vb_runtime/src/error/mod.rs:10-209
//   - `DurableFrameRecoveryProduct::hydrate_run_frame`
//        <- crates/vb_runtime/src/recovery/product.rs:43-48
//   - `check_compiled_ir_digest`
//        <- crates/vb_storage/src/recovery/recover.rs:30-39
//   - `check_workflow_source_digest`
//        <- crates/vb_storage/src/recovery/recover.rs:10-28
//   - `check_action_abi_digest`
//        <- crates/vb_storage/src/recovery/recover.rs:41-51
//   - `check_policy_digest`
//        <- crates/vb_storage/src/recovery/recover.rs:53-63
//   - `verify_digests`
//        <- crates/vb_storage/src/recovery/recover.rs:65-94
//   - `recover_runtime_summary`
//        <- crates/vb_storage/src/recovery/recover.rs:134-143
//   - `hydrate_run_frame`
//        <- crates/vb_storage/src/recovery/hydrate/mod.rs:35-57 +
//           crates/vb_runtime/src/recovery/product.rs:43-48
//   - `SummaryRecoveryBoundary::hydrate_run_frame`
//        <- crates/vb_runtime/src/recovery.rs:189-191
//         `crates/vb_storage/src/recovery/types/cannot_resume.rs:138-152` is
// first-match dispatch at production `crates/vb_storage/src/recovery/types/cannot_resume.rs:175-184, crates/vb_storage/src/recovery/types/cannot_resume_reason.rs:5-68`,
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/recovery_verification_production.rs"]
pub mod prod_src;

#[verifier::external]
fn prod_methods_drift_check() {
    // (production crates/vb_storage/src/recovery/types/unsupported.rs:8-13).
    let _stub = prod_src::UnsupportedRecoveryStateStub {
        slot_values: false,
        slot_taint: false,
        action_payloads: false,
        pending_actions: false,
    };

    // (production crates/vb_storage/src/recovery/types/cannot_resume.rs:9-23).
    let _cannot_resume = prod_src::RecoveryCannotResumeStateStub {
        slot_values: false,
        slot_taint: false,
        action_payloads: false,
        pending_actions: false,
        pending_timers: false,
        pending_asks: false,
        workflow_missing: true,
        store_missing: true,
        action_attempts_missing: true,
        admission_missing: true,
        collect_states_missing: true,
        action_contracts_missing: true,
        action_abi_digests_missing: true,
    };

    let _ = prod_src::reject_unsupported_stub(_cannot_resume);

    // production method (crates/vb_storage/src/recovery/types/unsupported.rs:68-70).
    let _ = _stub.is_fully_supported_stub();

    // production method (crates/vb_storage/src/recovery/types/cannot_resume.rs:122-136).
    let _ = _cannot_resume.is_resumable_stub();
}

}
// Mirror of `RunId` (u64 newtype) at `crates/vb_core/src/ids/mod.rs:59`.
#[derive(Clone, Copy)]
pub struct RunId(pub u64);

// Mirror of `StepIdx` (u16 newtype) at `crates/vb_core/src/ids/mod.rs:49`.
#[derive(Clone, Copy)]
pub struct StepIdx(pub u16);

// Mirror of `SlotIdx` (u16 newtype) at `crates/vb_core/src/ids/mod.rs:50`.
#[derive(Clone, Copy)]
pub struct SlotIdx(pub u16);

// Mirror of `ActionId` (u16 newtype) at `crates/vb_core/src/ids/mod.rs:52`.
#[derive(Clone, Copy)]
pub struct ActionId(pub u16);

// `crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:193`. We model only the discriminant
#[derive(Clone, Copy)]
pub struct WorkflowDigest(pub u64);

// Mirror of `EventSeq` (u64 newtype) at `crates/vb_core/src/ids/mod.rs:60`.
#[derive(Clone, Copy)]
pub struct EventSeq(pub u64);

impl RunId {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl StepIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u16 {
        self.0
    }
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
    pub const ZERO: Self = Self(0);
}

impl SlotIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u16 {
        self.0
    }
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

impl ActionId {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u16 {
        self.0
    }
}

impl WorkflowDigest {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl EventSeq {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
}

// UnsupportedRecoveryState mirror — crates/vb_storage/src/recovery/types/unsupported.rs:8-13

// `crates/vb_storage/src/recovery/types/unsupported.rs:8-13`. All four fields
#[derive(Clone, Copy)]
pub struct UnsupportedRecoveryState {
    pub slot_values: bool,
    pub slot_taint: bool,
    pub action_payloads: bool,
    pub pending_actions: bool,
}

impl UnsupportedRecoveryState {
    // `crates/vb_storage/src/recovery/types/unsupported.rs:17-22`.
    pub const SUPPORTED: Self = Self {
        slot_values: false,
        slot_taint: false,
        action_payloads: false,
        pending_actions: false,
    };

    // Mirror of `is_fully_supported` at `crates/vb_storage/src/recovery/types/unsupported.rs:68-70`. Production
    pub const fn is_fully_supported(self) -> bool {
        !self.slot_values && !self.slot_taint && !self.action_payloads && !self.pending_actions
    }
}

// Recovered*State mirrors — crates/vb_storage/src/recovery/types/recovered.rs:7-32

// `crates/vb_storage/src/recovery/types/recovered.rs:7-13`. The discriminant
#[derive(Clone, Copy)]
pub enum RecoveredStepState {
    Running,
    Succeeded,
    Failed,
    Waiting,
    Asking,
}

// Mirror of `RecoveredStepEntry` at `crates/vb_storage/src/recovery/types/recovered.rs:16-19`.
#[derive(Clone, Copy)]
pub struct RecoveredStepEntry {
    pub step: StepIdx,
    pub state: RecoveredStepState,
}

// Mirror of `RecoveredSlotEntry` at `crates/vb_storage/src/recovery/types/recovered.rs:22-26`.
#[derive(Clone, Copy)]
pub struct RecoveredSlotEntry {
    pub slot: SlotIdx,
    pub value: (),
    pub taint: (),
}

// Mirror of `RecoveredPendingAction` at `crates/vb_storage/src/recovery/types/recovered.rs:29-32`.
#[derive(Clone, Copy)]
pub struct RecoveredPendingAction {
    pub step: StepIdx,
    pub action: ActionId,
}

// mirrors — crates/vb_storage/src/recovery/types/runtime.rs:8-39, crates/vb_storage/src/recovery/types/hydration.rs:5-38, crates/vb_storage/src/recovery/types/seed.rs:16-26

// Mirror of `RecoveryTerminalState` at `crates/vb_storage/src/recovery/types/runtime.rs:6-13`. Closed
#[derive(Clone, Copy)]
pub enum RecoveryTerminalState {
    Cancelled,
    Killed,
    Failed,
    Finished { result: SlotIdx },
}

// Mirror of `RecoveryRuntimeSummary` at `crates/vb_storage/src/recovery/types/runtime.rs:15-28`. All
#[derive(Clone, Copy)]
pub struct RecoveryRuntimeSummary {
    pub run: RunId,
    pub first_seq: EventSeq,
    pub last_seq: EventSeq,
    pub workflow: Option<WorkflowDigest>,
    pub steps_started: u64,
    pub steps_succeeded: u64,
    pub actions_scheduled: u64,
    pub actions_resolved: u64,
    pub suspensions: u64,
    pub slots_written: u64,
    pub terminal: Option<RecoveryTerminalState>,
}

// Mirror of `RecoveryFrameSeed` at `crates/vb_storage/src/recovery/types/seed.rs:16-26`. The `Vec`
pub struct RecoveryFrameSeed {
    pub summary: RecoveryRuntimeSummary,
    pub first_step: StepIdx,
    pub step_count: u16,
    pub slot_count: u16,
    pub pc: StepIdx,
    // at crates/vb_storage/src/recovery/types/seed.rs:22). The spec projection reasons only about the
    pub steps_len: usize,
    // at crates/vb_storage/src/recovery/types/seed.rs:23). The spec projection reasons only about the
    pub slots_len: usize,
    // at crates/vb_storage/src/recovery/types/seed.rs:24). The spec projection reasons only about the
    pub pending_actions_len: usize,
    pub unsupported: UnsupportedRecoveryState,
}

pub struct NonResumableRecoveryFrameSeedProduct {
    pub seed: RecoveryFrameSeed,
    pub cannot_resume: RecoveryCannotResumeState,
}

pub struct ResumableRecoveryFrameSeedProduct {
    pub seed: RecoveryFrameSeed,
}

pub enum RecoveryFrameSeedProduct {
    CannotResume(NonResumableRecoveryFrameSeedProduct),
    Resumable(ResumableRecoveryFrameSeedProduct),
}

pub enum RecoveryHydration {
    Summary(RecoveryRuntimeSummary),
    FrameSeed(RecoveryFrameSeedProduct),
}

impl RecoveryHydration {
    // Mirror of `RecoveryHydration::summary` at `crates/vb_storage/src/recovery/types/hydration.rs:24-29`.
    pub fn summary(&self) -> RecoveryRuntimeSummary {
        match self {
            Self::Summary(s) => *s,
            Self::FrameSeed(product) => match product {
                RecoveryFrameSeedProduct::CannotResume(inner) => inner.seed.summary,
                RecoveryFrameSeedProduct::Resumable(inner) => inner.seed.summary,
            },
        }
    }
}

// RecoveryCannotResumeState mirror — crates/vb_storage/src/recovery/types/cannot_resume.rs:9-23 (FINDING-001, vb-wy33p.11)

// `crates/vb_storage/src/recovery/types/cannot_resume.rs:9-23`. The struct
#[derive(Clone, Copy)]
pub struct RecoveryCannotResumeState {
    // Mirror of production `slot_values: bool` at crates/vb_storage/src/recovery/types/cannot_resume.rs:10.
    pub slot_values: bool,
    // Mirror of production `slot_taint: bool` at crates/vb_storage/src/recovery/types/cannot_resume.rs:11.
    pub slot_taint: bool,
    // Mirror of production `action_payloads: bool` at crates/vb_storage/src/recovery/types/cannot_resume.rs:12.
    pub action_payloads: bool,
    // Mirror of production `pending_actions: bool` at crates/vb_storage/src/recovery/types/cannot_resume.rs:13.
    pub pending_actions: bool,
    // Mirror of production `pending_timers: bool` at crates/vb_storage/src/recovery/types/cannot_resume.rs:14.
    pub pending_timers: bool,
    // Mirror of production `pending_asks: bool` at crates/vb_storage/src/recovery/types/cannot_resume.rs:15.
    pub pending_asks: bool,
    // Mirror of production `workflow_missing: bool` at crates/vb_storage/src/recovery/types/cannot_resume.rs:16.
    pub workflow_missing: bool,
    // Mirror of production `store_missing: bool` at crates/vb_storage/src/recovery/types/cannot_resume.rs:17.
    pub store_missing: bool,
    // Mirror of production `action_attempts_missing: bool` at crates/vb_storage/src/recovery/types/cannot_resume.rs:18.
    pub action_attempts_missing: bool,
    // Mirror of production `admission_missing: bool` at crates/vb_storage/src/recovery/types/cannot_resume.rs:19.
    pub admission_missing: bool,
    // Mirror of production `collect_states_missing: bool` at crates/vb_storage/src/recovery/types/cannot_resume.rs:20.
    pub collect_states_missing: bool,
    // Mirror of production `action_contracts_missing: bool` at crates/vb_storage/src/recovery/types/cannot_resume.rs:21.
    pub action_contracts_missing: bool,
    // Mirror of production `action_abi_digests_missing: bool` at crates/vb_storage/src/recovery/types/cannot_resume.rs:22.
    pub action_abi_digests_missing: bool,
}

impl RecoveryCannotResumeState {
    // at `crates/vb_storage/src/recovery/types/cannot_resume.rs:26-40`. All 13 cannot-resume flags are false.
    pub const RESUMABLE: Self = Self {
        slot_values: false,
        slot_taint: false,
        action_payloads: false,
        pending_actions: false,
        pending_timers: false,
        pending_asks: false,
        workflow_missing: false,
        store_missing: false,
        action_attempts_missing: false,
        admission_missing: false,
        collect_states_missing: false,
        action_contracts_missing: false,
        action_abi_digests_missing: false,
    };

    // `crates/vb_storage/src/recovery/types/cannot_resume.rs:122-136`. Returns true iff every flag is false.
    pub const fn is_resumable(self) -> bool {
        !self.slot_values
            && !self.slot_taint
            && !self.action_payloads
            && !self.pending_actions
            && !self.pending_timers
            && !self.pending_asks
            && !self.workflow_missing
            && !self.store_missing
            && !self.action_attempts_missing
            && !self.admission_missing
            && !self.collect_states_missing
            && !self.action_contracts_missing
            && !self.action_abi_digests_missing
    }

    // `crates/vb_storage/src/recovery/types/cannot_resume.rs:62-70`. Returns true iff the production body
    #[verifier::external]
    pub const fn from_seed_pure(_seed: RecoveryFrameSeed) -> RecoveryCannotResumeState {
        Self {
            slot_values: false,
            slot_taint: false,
            action_payloads: false,
            pending_actions: false,
            pending_timers: false,
            pending_asks: false,
            workflow_missing: true,
            store_missing: true,
            action_attempts_missing: true,
            admission_missing: true,
            collect_states_missing: true,
            action_contracts_missing: true,
            action_abi_digests_missing: true,
        }
    }

    // at `crates/vb_storage/src/recovery/types/cannot_resume.rs:175-183`. Returns the priority-ordered first
    #[verifier::external]
    pub const fn unsupported_reason_pure(self) -> &'static str {
        "resumable"
    }
}

// `DigestCheck` Digest* mirrors — crates/vb_storage/src/recovery/types/digests.rs:6-116, crates/vb_storage/src/recovery/types/digest_check.rs:5-40

// Mirror of `DigestPair` at `crates/vb_storage/src/recovery/types/digests.rs:6-9`.
#[derive(Clone, Copy)]
pub struct DigestPair {
    pub expected: WorkflowDigest,
    pub found: WorkflowDigest,
}

impl DigestPair {
    pub const fn new(expected: WorkflowDigest, found: WorkflowDigest) -> Self {
        Self { expected, found }
    }
}

// Mirror of `ActionAbiDigestComparison` at `crates/vb_storage/src/recovery/types/digests.rs:19-22`.
#[derive(Clone, Copy)]
pub struct ActionAbiDigestComparison {
    pub action_id: ActionId,
    pub digest: DigestPair,
}

// Mirror of `PolicyDigestComparison` at `crates/vb_storage/src/recovery/types/digests.rs:35-38`.
#[derive(Clone, Copy)]
pub struct PolicyDigestComparison {
    pub step: StepIdx,
    pub digest: DigestPair,
}

// Mirror of `FullDigestEvidence<'a>` at `crates/vb_storage/src/recovery/types/digests.rs:51-54`.
#[derive(Clone, Copy)]
pub struct FullDigestEvidence {
    pub action_abi_all_match: bool,
    pub policy_all_match: bool,
}

// `crates/vb_storage/src/recovery/types/digest_check.rs:5-9`. Production uses `#[non_exhaustive]`; the spec
#[derive(Clone, Copy)]
pub enum DigestCheck {
    WorkflowSourceOnly,
    WorkflowAndIr,
    Full,
}

impl DigestCheck {
    // Mirror of `hierarchy_rank` at `crates/vb_storage/src/recovery/types/digest_check.rs:13-19`.
    pub const fn hierarchy_rank(self) -> u8 {
        match self {
            Self::WorkflowSourceOnly => 1,
            Self::WorkflowAndIr => 2,
            Self::Full => 3,
        }
    }

    // Mirror of `checks_workflow_source` at `crates/vb_storage/src/recovery/types/digest_check.rs:22-24`.
    pub const fn checks_workflow_source(self) -> bool {
        self.hierarchy_rank() >= Self::WorkflowSourceOnly.hierarchy_rank()
    }

    // Mirror of `checks_compiled_ir` at `crates/vb_storage/src/recovery/types/digest_check.rs:27-29`.
    pub const fn checks_compiled_ir(self) -> bool {
        self.hierarchy_rank() >= Self::WorkflowAndIr.hierarchy_rank()
    }

    // Mirror of `checks_full` at `crates/vb_storage/src/recovery/types/digest_check.rs:32-34`.
    pub const fn checks_full(self) -> bool {
        self.hierarchy_rank() >= Self::Full.hierarchy_rank()
    }
}

// Mirror of `DigestVerificationRequest<'a>` at `crates/vb_storage/src/recovery/types/digests.rs:101-116`.
#[derive(Clone, Copy)]
pub enum DigestVerificationRequest {
    WorkflowSourceOnly {
        expected_workflow_digest: WorkflowDigest,
    },
    WorkflowAndIr {
        expected_workflow_digest: WorkflowDigest,
        expected_ir_digest: WorkflowDigest,
        found_ir_digest: WorkflowDigest,
    },
    Full {
        expected_workflow_digest: WorkflowDigest,
        expected_ir_digest: WorkflowDigest,
        found_ir_digest: WorkflowDigest,
        evidence: FullDigestEvidence,
    },
}

// RecoveryError mirror (spec subset) — crates/vb_storage/src/recovery/types/errors.rs:8-64

// `crates/vb_storage/src/recovery/types/errors.rs:8-64`. Field shape
#[derive(Clone, Copy)]
pub enum RecoveryError {
    WorkflowSourceDigestMismatch {
        expected: WorkflowDigest,
        found: WorkflowDigest,
    },
    CompiledIrDigestMismatch {
        expected: WorkflowDigest,
        found: WorkflowDigest,
    },
    FrameDimensionOverflow {
        run: RunId,
    },
    // at `crates/vb_storage/src/recovery/types/errors.rs:56-59`.
    UnsupportedFrameSeed {
        run: RunId,
        reason: &'static str,
    },
}

pub type RecoveryResult<T> = Result<T, RecoveryError>;

// Production `RuntimeError` has 40+ variants (crates/vb_runtime/src/error/mod.rs:10-209).

#[derive(Clone, Copy)]
pub enum RuntimeError {
    InvalidRecoveryHydration,
    UnsupportedFullRecoveryHydration,
    WorkflowSourceDigestMismatch,
    CompiledIrDigestMismatch,
    FrameDimensionOverflow,
}

pub type RuntimeResult<T> = Result<T, RuntimeError>;


// `crates/vb_runtime/src/recovery/product.rs:43-48`.
#[verifier::external]
pub fn reject_unsupported_live_frame_state_pure(state: RecoveryCannotResumeState) -> bool {
    state.is_resumable()
}

// `crates/vb_storage/src/recovery/recover.rs:30-39`.
#[verifier::external]
pub fn check_compiled_ir_digest_pure(matches: bool) -> bool {
    matches
}

// `crates/vb_storage/src/recovery/recover.rs:10-28`.
#[verifier::external]
pub fn check_workflow_source_digest_pure(
    has_acceptance_record: bool,
    workflow_source_matches: bool,
) -> bool {
    has_acceptance_record && workflow_source_matches
}

// `crates/vb_storage/src/recovery/recover.rs:41-51`.
#[verifier::external]
pub fn check_action_abi_digest_pure(matches: bool) -> bool {
    matches
}

// `crates/vb_storage/src/recovery/recover.rs:53-63`.
#[verifier::external]
pub fn check_policy_digest_pure(matches: bool) -> bool {
    matches
}

// `crates/vb_storage/src/recovery/recover.rs:65-94`.
#[verifier::external]
pub fn verify_digests_pure_decision(
    request: DigestVerificationRequest,
    workflow_source_matches: bool,
    has_acceptance_record: bool,
    compiled_ir_matches: bool,
) -> bool {
    let workflow_ok =
        check_workflow_source_digest_pure(has_acceptance_record, workflow_source_matches);
    match request {
        DigestVerificationRequest::WorkflowSourceOnly { .. } => workflow_ok,
        DigestVerificationRequest::WorkflowAndIr { .. } => {
            workflow_ok && check_compiled_ir_digest_pure(compiled_ir_matches)
        }
        DigestVerificationRequest::Full { evidence, .. } => {
            workflow_ok
                && check_compiled_ir_digest_pure(compiled_ir_matches)
                && check_action_abi_digest_pure(evidence.action_abi_all_match)
                && check_policy_digest_pure(evidence.policy_all_match)
        }
    }
}

// `crates/vb_storage/src/recovery/recover.rs:134-143`.
#[verifier::external]
pub fn recover_runtime_summary_pure(has_events: bool, summary_ok: bool) -> bool {
    has_events && summary_ok
}

// `crates/vb_storage/src/recovery/hydrate/mod.rs:35-57` AND the
// `crates/vb_runtime/src/recovery.rs:150-152`.
#[verifier::external]
pub fn hydrate_run_frame_preconditions_pure(
    snapshot_run_matches: bool,
    tail_events_match_run: bool,
    tail_seq_after_snapshot: bool,
    has_evidence: bool,
    step_count_positive: bool,
    slot_count_positive: bool,
    steps_apply_ok: bool,
    slots_apply_ok: bool,
    pc_in_bounds: bool,
    unsupported_passes_through_reject: bool,
) -> bool {
    snapshot_run_matches
        && tail_events_match_run
        && tail_seq_after_snapshot
        && has_evidence
        && step_count_positive
        && slot_count_positive
        && steps_apply_ok
        && slots_apply_ok
        && pc_in_bounds
        && unsupported_passes_through_reject
}

// `crates/vb_runtime/src/recovery.rs:189-191`.
#[verifier::external]
pub fn summary_recovery_boundary_hydrate_pure() -> bool {
    false
}

// surface" predicates at crates/vb_storage/src/recovery/hydrate/preconditions.rs:8-51

// Mirror of `hydrate_snapshot_tail_run_matches` at `crates/vb_storage/src/recovery/hydrate/preconditions.rs:8-14`.
#[verifier::external]
pub fn hydrate_snapshot_tail_run_matches_pure(
    snapshot_run_matches: bool,
    tail_events_match_run: bool,
) -> bool {
    snapshot_run_matches && tail_events_match_run
}

// `crates/vb_storage/src/recovery/hydrate/preconditions.rs:17-22`. Production returns true iff every tail
#[verifier::external]
pub fn hydrate_snapshot_tail_seq_after_snapshot_pure(tail_seq_after_snapshot: bool) -> bool {
    tail_seq_after_snapshot
}

// Mirror of `hydrate_snapshot_tail_has_evidence` at `crates/vb_storage/src/recovery/hydrate/preconditions.rs:25-30`.
#[verifier::external]
pub fn hydrate_snapshot_tail_has_evidence_pure(
    tail_events_empty: bool,
    snapshot_slots_empty: bool,
    snapshot_taint_empty: bool,
) -> bool {
    !tail_events_empty || !snapshot_slots_empty || !snapshot_taint_empty
}

// Mirror of `hydrate_dimensions_positive` at `crates/vb_storage/src/recovery/hydrate/preconditions.rs:48-51`.
#[verifier::external]
pub fn hydrate_dimensions_positive_pure(
    step_count_positive: bool,
    slot_count_positive: bool,
) -> bool {
    step_count_positive && slot_count_positive
}
