#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/recovery_verification_production.rs"]
pub mod prod_src;

#[verifier::external]
fn prod_methods_drift_check() {
    let _stub = prod_src::UnsupportedRecoveryStateStub {
        slot_values: false,
        slot_taint: false,
        action_payloads: false,
        pending_actions: false,
    };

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

    let _ = _stub.is_fully_supported_stub();

    let _ = _cannot_resume.is_resumable_stub();
}

}
#[derive(Clone, Copy)]
pub struct RunId(pub u64);

#[derive(Clone, Copy)]
pub struct StepIdx(pub u16);

#[derive(Clone, Copy)]
pub struct SlotIdx(pub u16);

#[derive(Clone, Copy)]
pub struct ActionId(pub u16);

#[derive(Clone, Copy)]
pub struct WorkflowDigest(pub u64);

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


#[derive(Clone, Copy)]
pub struct UnsupportedRecoveryState {
    pub slot_values: bool,
    pub slot_taint: bool,
    pub action_payloads: bool,
    pub pending_actions: bool,
}

impl UnsupportedRecoveryState {
    pub const SUPPORTED: Self = Self {
        slot_values: false,
        slot_taint: false,
        action_payloads: false,
        pending_actions: false,
    };

    pub const fn is_fully_supported(self) -> bool {
        !self.slot_values && !self.slot_taint && !self.action_payloads && !self.pending_actions
    }
}


#[derive(Clone, Copy)]
pub enum RecoveredStepState {
    Running,
    Succeeded,
    Failed,
    Waiting,
    Asking,
}

#[derive(Clone, Copy)]
pub struct RecoveredStepEntry {
    pub step: StepIdx,
    pub state: RecoveredStepState,
}

#[derive(Clone, Copy)]
pub struct RecoveredSlotEntry {
    pub slot: SlotIdx,
    pub value: (),
    pub taint: (),
}

#[derive(Clone, Copy)]
pub struct RecoveredPendingAction {
    pub step: StepIdx,
    pub action: ActionId,
}


#[derive(Clone, Copy)]
pub enum RecoveryTerminalState {
    Cancelled,
    Killed,
    Failed,
    Finished { result: SlotIdx },
}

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

pub struct RecoveryFrameSeed {
    pub summary: RecoveryRuntimeSummary,
    pub first_step: StepIdx,
    pub step_count: u16,
    pub slot_count: u16,
    pub pc: StepIdx,
    pub steps_len: usize,
    pub slots_len: usize,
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


#[derive(Clone, Copy)]
pub struct RecoveryCannotResumeState {
    pub slot_values: bool,
    pub slot_taint: bool,
    pub action_payloads: bool,
    pub pending_actions: bool,
    pub pending_timers: bool,
    pub pending_asks: bool,
    pub workflow_missing: bool,
    pub store_missing: bool,
    pub action_attempts_missing: bool,
    pub admission_missing: bool,
    pub collect_states_missing: bool,
    pub action_contracts_missing: bool,
    pub action_abi_digests_missing: bool,
}

impl RecoveryCannotResumeState {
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

    #[verifier::external]
    pub const fn unsupported_reason_pure(self) -> &'static str {
        "resumable"
    }
}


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

#[derive(Clone, Copy)]
pub struct ActionAbiDigestComparison {
    pub action_id: ActionId,
    pub digest: DigestPair,
}

#[derive(Clone, Copy)]
pub struct PolicyDigestComparison {
    pub step: StepIdx,
    pub digest: DigestPair,
}

#[derive(Clone, Copy)]
pub struct FullDigestEvidence {
    pub action_abi_all_match: bool,
    pub policy_all_match: bool,
}

#[derive(Clone, Copy)]
pub enum DigestCheck {
    WorkflowSourceOnly,
    WorkflowAndIr,
    Full,
}

impl DigestCheck {
    pub const fn hierarchy_rank(self) -> u8 {
        match self {
            Self::WorkflowSourceOnly => 1,
            Self::WorkflowAndIr => 2,
            Self::Full => 3,
        }
    }

    pub const fn checks_workflow_source(self) -> bool {
        self.hierarchy_rank() >= Self::WorkflowSourceOnly.hierarchy_rank()
    }

    pub const fn checks_compiled_ir(self) -> bool {
        self.hierarchy_rank() >= Self::WorkflowAndIr.hierarchy_rank()
    }

    pub const fn checks_full(self) -> bool {
        self.hierarchy_rank() >= Self::Full.hierarchy_rank()
    }
}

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
    UnsupportedFrameSeed {
        run: RunId,
        reason: &'static str,
    },
}

pub type RecoveryResult<T> = Result<T, RecoveryError>;


#[derive(Clone, Copy)]
pub enum RuntimeError {
    InvalidRecoveryHydration,
    UnsupportedFullRecoveryHydration,
    WorkflowSourceDigestMismatch,
    CompiledIrDigestMismatch,
    FrameDimensionOverflow,
}

pub type RuntimeResult<T> = Result<T, RuntimeError>;


#[verifier::external]
pub fn reject_unsupported_live_frame_state_pure(state: RecoveryCannotResumeState) -> bool {
    state.is_resumable()
}

#[verifier::external]
pub fn check_compiled_ir_digest_pure(matches: bool) -> bool {
    matches
}

#[verifier::external]
pub fn check_workflow_source_digest_pure(
    has_acceptance_record: bool,
    workflow_source_matches: bool,
) -> bool {
    has_acceptance_record && workflow_source_matches
}

#[verifier::external]
pub fn check_action_abi_digest_pure(matches: bool) -> bool {
    matches
}

#[verifier::external]
pub fn check_policy_digest_pure(matches: bool) -> bool {
    matches
}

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

#[verifier::external]
pub fn recover_runtime_summary_pure(has_events: bool, summary_ok: bool) -> bool {
    has_events && summary_ok
}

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

#[verifier::external]
pub fn summary_recovery_boundary_hydrate_pure() -> bool {
    false
}


#[verifier::external]
pub fn hydrate_snapshot_tail_run_matches_pure(
    snapshot_run_matches: bool,
    tail_events_match_run: bool,
) -> bool {
    snapshot_run_matches && tail_events_match_run
}

#[verifier::external]
pub fn hydrate_snapshot_tail_seq_after_snapshot_pure(tail_seq_after_snapshot: bool) -> bool {
    tail_seq_after_snapshot
}

#[verifier::external]
pub fn hydrate_snapshot_tail_has_evidence_pure(
    tail_events_empty: bool,
    snapshot_slots_empty: bool,
    snapshot_taint_empty: bool,
) -> bool {
    !tail_events_empty || !snapshot_slots_empty || !snapshot_taint_empty
}

#[verifier::external]
pub fn hydrate_dimensions_positive_pure(
    step_count_positive: bool,
    slot_count_positive: bool,
) -> bool {
    step_count_positive && slot_count_positive
}
