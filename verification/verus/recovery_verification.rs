use vstd::prelude::*;

pub const CANNOT_RESUME_REASONS: [&str; 13] = [
    "slot_values",
    "slot_taint",
    "action_payloads",
    "pending_actions",
    "pending_timers",
    "pending_asks",
    "workflow_missing",
    "store_missing",
    "action_attempts_missing",
    "admission_missing",
    "collect_states_missing",
    "action_contracts_missing",
    "action_abi_digests_missing",
];

verus! {

#[path = "extern_recovery_verification.rs"]
mod production;

#[path = "_production_strong_bind_recovery.rs"]
mod production_strong;

pub use production_strong::{
    CannotResumeClass,
    MissingRunStateComponent,
    MissingRunStateComponents,
    priority_reason,
};

pub use production::{
    ActionAbiDigestComparison,
    ActionId,
    DigestCheck,
    DigestPair,
    DigestVerificationRequest,
    EventSeq,
    FullDigestEvidence,
    PolicyDigestComparison,
    RecoveredPendingAction,
    RecoveredSlotEntry,
    RecoveredStepEntry,
    RecoveredStepState,
    RecoveryCannotResumeState,
    RecoveryError,
    RecoveryFrameSeed,
    RecoveryHydration,
    RecoveryResult,
    RecoveryRuntimeSummary,
    RecoveryTerminalState,
    RunId,
    RuntimeError,
    RuntimeResult,
    SlotIdx,
    StepIdx,
    UnsupportedRecoveryState,
    WorkflowDigest,
    check_action_abi_digest_pure,
    check_compiled_ir_digest_pure,
    check_policy_digest_pure,
    check_workflow_source_digest_pure,
    hydrate_dimensions_positive_pure,
    hydrate_run_frame_preconditions_pure,
    hydrate_snapshot_tail_has_evidence_pure,
    hydrate_snapshot_tail_run_matches_pure,
    hydrate_snapshot_tail_seq_after_snapshot_pure,
    recover_runtime_summary_pure,
    reject_unsupported_live_frame_state_pure,
    summary_recovery_boundary_hydrate_pure,
    verify_digests_pure_decision,
};

pub open spec fn spec_reject_unsupported_passes(state: RecoveryCannotResumeState) -> bool {
    spec_cannot_resume_is_resumable(state)
}

pub open spec fn spec_is_fully_supported(state: UnsupportedRecoveryState) -> bool {
    !state.slot_values && !state.slot_taint && !state.action_payloads && !state.pending_actions
}

pub open spec fn spec_check_workflow_source_digest(
    has_acceptance_record: bool,
    workflow_source_matches: bool,
) -> bool {
    has_acceptance_record && workflow_source_matches
}

pub open spec fn spec_check_compiled_ir_digest(matches: bool) -> bool {
    matches
}

pub open spec fn spec_check_action_abi_digest(matches: bool) -> bool {
    matches
}

pub open spec fn spec_check_policy_digest(matches: bool) -> bool {
    matches
}

pub open spec fn spec_verify_digests(
    request: DigestVerificationRequest,
    workflow_source_matches: bool,
    has_acceptance_record: bool,
    compiled_ir_matches: bool,
) -> bool {
    let workflow_ok = spec_check_workflow_source_digest(
        has_acceptance_record,
        workflow_source_matches,
    );
    match request {
        DigestVerificationRequest::WorkflowSourceOnly { .. } => workflow_ok,
        DigestVerificationRequest::WorkflowAndIr { .. } => {
            workflow_ok && spec_check_compiled_ir_digest(compiled_ir_matches)
        },
        DigestVerificationRequest::Full { evidence, .. } => {
            workflow_ok && spec_check_compiled_ir_digest(compiled_ir_matches)
                && spec_check_action_abi_digest(evidence.action_abi_all_match)
                && spec_check_policy_digest(evidence.policy_all_match)
        },
    }
}

pub open spec fn spec_recover_runtime_summary(has_events: bool, summary_ok: bool) -> bool {
    has_events && summary_ok
}

pub open spec fn spec_hydrate_run_frame_preconditions(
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
    &&& snapshot_run_matches
    &&& tail_events_match_run
    &&& tail_seq_after_snapshot
    &&& has_evidence
    &&& step_count_positive
    &&& slot_count_positive
    &&& steps_apply_ok
    &&& slots_apply_ok
    &&& pc_in_bounds
    &&& unsupported_passes_through_reject
}

pub open spec fn spec_summary_boundary_never_hydrates() -> bool {
    false
}

pub open spec fn spec_cannot_resume_is_resumable(state: RecoveryCannotResumeState) -> bool {
    !state.slot_values && !state.slot_taint && !state.action_payloads && !state.pending_actions
        && !state.pending_timers && !state.pending_asks && !state.workflow_missing
        && !state.store_missing && !state.action_attempts_missing && !state.admission_missing
        && !state.collect_states_missing && !state.action_contracts_missing
        && !state.action_abi_digests_missing
}

pub open spec fn spec_unsupported_reason(state: RecoveryCannotResumeState) -> &'static str {
    if state.slot_values {
        "slot_values"
    } else if state.slot_taint {
        "slot_taint"
    } else if state.action_payloads {
        "action_payloads"
    } else if state.pending_actions {
        "pending_actions"
    } else if state.pending_timers {
        "pending_timers"
    } else if state.pending_asks {
        "pending_asks"
    } else if state.workflow_missing {
        "workflow_missing"
    } else if state.store_missing {
        "store_missing"
    } else if state.action_attempts_missing {
        "action_attempts_missing"
    } else if state.admission_missing {
        "admission_missing"
    } else if state.collect_states_missing {
        "collect_states_missing"
    } else if state.action_contracts_missing {
        "action_contracts_missing"
    } else if state.action_abi_digests_missing {
        "action_abi_digests_missing"
    } else {
        "resumable"
    }
}

pub open spec fn spec_classify_seed_cannot_resume(
    seed_supported_flags: RecoveryCannotResumeState,
) -> RecoveryCannotResumeState {
    RecoveryCannotResumeState {
        slot_values: seed_supported_flags.slot_values,
        slot_taint: seed_supported_flags.slot_taint,
        action_payloads: seed_supported_flags.action_payloads,
        pending_actions: seed_supported_flags.pending_actions,
        pending_timers: seed_supported_flags.pending_timers,
        pending_asks: seed_supported_flags.pending_asks,
        workflow_missing: true,
        store_missing: true,
        action_attempts_missing: true,
        admission_missing: true,
        collect_states_missing: true,
        action_contracts_missing: true,
        action_abi_digests_missing: true,
    }
}

pub fn reject_unsupported_live_frame_state(state: RecoveryCannotResumeState) -> bool {
    production::reject_unsupported_live_frame_state_pure(state)
}

pub fn check_compiled_ir_digest(matches: bool) -> bool {
    production::check_compiled_ir_digest_pure(matches)
}

pub fn check_workflow_source_digest(
    has_acceptance_record: bool,
    workflow_source_matches: bool,
) -> bool {
    production::check_workflow_source_digest_pure(has_acceptance_record, workflow_source_matches)
}

pub fn check_action_abi_digest(matches: bool) -> bool {
    production::check_action_abi_digest_pure(matches)
}

pub fn check_policy_digest(matches: bool) -> bool {
    production::check_policy_digest_pure(matches)
}

pub fn verify_digests(
    request: DigestVerificationRequest,
    workflow_source_matches: bool,
    has_acceptance_record: bool,
    compiled_ir_matches: bool,
) -> bool {
    production::verify_digests_pure_decision(
        request,
        workflow_source_matches,
        has_acceptance_record,
        compiled_ir_matches,
    )
}

pub fn recover_runtime_summary(has_events: bool, summary_ok: bool) -> bool {
    production::recover_runtime_summary_pure(has_events, summary_ok)
}

pub fn hydrate_run_frame_preconditions(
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
    production::hydrate_run_frame_preconditions_pure(
        snapshot_run_matches,
        tail_events_match_run,
        tail_seq_after_snapshot,
        has_evidence,
        step_count_positive,
        slot_count_positive,
        steps_apply_ok,
        slots_apply_ok,
        pc_in_bounds,
        unsupported_passes_through_reject,
    )
}

pub fn summary_boundary_hydrate() -> bool {
    production::summary_recovery_boundary_hydrate_pure()
}

pub fn cannot_resume_state(seed: RecoveryFrameSeed) -> RecoveryCannotResumeState {
    RecoveryCannotResumeState::from_seed_pure(seed)
}

pub fn cannot_resume_is_resumable(state: RecoveryCannotResumeState) -> bool {
    state.is_resumable()
}

pub fn unsupported_reason(state: RecoveryCannotResumeState) -> &'static str {
    state.unsupported_reason_pure()
}

pub fn hydrate_snapshot_tail_run_matches(
    snapshot_run_matches: bool,
    tail_events_match_run: bool,
) -> bool {
    production::hydrate_snapshot_tail_run_matches_pure(snapshot_run_matches, tail_events_match_run)
}

pub fn hydrate_snapshot_tail_seq_after_snapshot(tail_seq_after_snapshot: bool) -> bool {
    production::hydrate_snapshot_tail_seq_after_snapshot_pure(tail_seq_after_snapshot)
}

pub fn hydrate_snapshot_tail_has_evidence(
    tail_events_empty: bool,
    snapshot_slots_empty: bool,
    snapshot_taint_empty: bool,
) -> bool {
    production::hydrate_snapshot_tail_has_evidence_pure(
        tail_events_empty,
        snapshot_slots_empty,
        snapshot_taint_empty,
    )
}

pub fn hydrate_dimensions_positive(step_count_positive: bool, slot_count_positive: bool) -> bool {
    production::hydrate_dimensions_positive_pure(step_count_positive, slot_count_positive)
}

pub assume_specification[ production::reject_unsupported_live_frame_state_pure ](
    state: RecoveryCannotResumeState,
) -> (result: bool)
    ensures
        result == spec_reject_unsupported_passes(state),
;

pub assume_specification[ production::check_compiled_ir_digest_pure ](matches: bool) -> (result:
    bool)
    ensures
        result == spec_check_compiled_ir_digest(matches),
;

pub assume_specification[ production::check_workflow_source_digest_pure ](
    has_acceptance_record: bool,
    workflow_source_matches: bool,
) -> (result: bool)
    ensures
        result == spec_check_workflow_source_digest(has_acceptance_record, workflow_source_matches),
;

pub assume_specification[ production::check_action_abi_digest_pure ](matches: bool) -> (result:
    bool)
    ensures
        result == spec_check_action_abi_digest(matches),
;

pub assume_specification[ production::check_policy_digest_pure ](matches: bool) -> (result: bool)
    ensures
        result == spec_check_policy_digest(matches),
;

pub assume_specification[ production::verify_digests_pure_decision ](
    request: DigestVerificationRequest,
    workflow_source_matches: bool,
    has_acceptance_record: bool,
    compiled_ir_matches: bool,
) -> (result: bool)
    ensures
        result == spec_verify_digests(
            request,
            workflow_source_matches,
            has_acceptance_record,
            compiled_ir_matches,
        ),
;

pub assume_specification[ production::recover_runtime_summary_pure ](
    has_events: bool,
    summary_ok: bool,
) -> (result: bool)
    ensures
        result == spec_recover_runtime_summary(has_events, summary_ok),
;

pub assume_specification[ production::hydrate_run_frame_preconditions_pure ](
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
) -> (result: bool)
    ensures
        result == spec_hydrate_run_frame_preconditions(
            snapshot_run_matches,
            tail_events_match_run,
            tail_seq_after_snapshot,
            has_evidence,
            step_count_positive,
            slot_count_positive,
            steps_apply_ok,
            slots_apply_ok,
            pc_in_bounds,
            unsupported_passes_through_reject,
        ),
;

pub assume_specification[ production::summary_recovery_boundary_hydrate_pure ]() -> (result: bool)
    ensures
        result == spec_summary_boundary_never_hydrates(),
;

pub assume_specification[ production::hydrate_snapshot_tail_run_matches_pure ](
    snapshot_run_matches: bool,
    tail_events_match_run: bool,
) -> (result: bool)
    ensures
        result == (snapshot_run_matches && tail_events_match_run),
;

pub assume_specification[ production::hydrate_snapshot_tail_seq_after_snapshot_pure ](
    tail_seq_after_snapshot: bool,
) -> (result: bool)
    ensures
        result == tail_seq_after_snapshot,
;

pub assume_specification[ production::hydrate_snapshot_tail_has_evidence_pure ](
    tail_events_empty: bool,
    snapshot_slots_empty: bool,
    snapshot_taint_empty: bool,
) -> (result: bool)
    ensures
        result == (!tail_events_empty || !snapshot_slots_empty || !snapshot_taint_empty),
;

pub assume_specification[ production::hydrate_dimensions_positive_pure ](
    step_count_positive: bool,
    slot_count_positive: bool,
) -> (result: bool)
    ensures
        result == (step_count_positive && slot_count_positive),
;

pub assume_specification[ <RecoveryCannotResumeState>::unsupported_reason_pure ](
    state: RecoveryCannotResumeState,
) -> (result: &'static str)
    ensures
        result == spec_unsupported_reason(state),
;

pub assume_specification[ <RecoveryCannotResumeState>::from_seed_pure ](
    seed: RecoveryFrameSeed,
) -> (result: RecoveryCannotResumeState)
    ensures
        result == spec_classify_seed_cannot_resume(RecoveryCannotResumeState::RESUMABLE),
        result.workflow_missing,
        result.store_missing,
        result.action_attempts_missing,
        result.admission_missing,
        result.collect_states_missing,
        result.action_contracts_missing,
        result.action_abi_digests_missing,
;

pub proof fn proof_reject_unsupported_slot_taint_alone(state: RecoveryCannotResumeState)
    requires
        state.slot_taint,
    ensures
        !spec_reject_unsupported_passes(state),
{
}

pub proof fn proof_reject_unsupported_slot_values_alone(state: RecoveryCannotResumeState)
    requires
        state.slot_values,
    ensures
        !spec_reject_unsupported_passes(state),
{
}

pub proof fn proof_reject_unsupported_action_payloads_alone(state: RecoveryCannotResumeState)
    requires
        state.action_payloads,
    ensures
        !spec_reject_unsupported_passes(state),
{
}

pub proof fn proof_pending_actions_unsupported_blocks_hydration(state: RecoveryCannotResumeState)
    requires
        state.pending_actions,
    ensures
        !spec_reject_unsupported_passes(state),
{
}

pub proof fn proof_no_rejection_when_supported(state: RecoveryCannotResumeState)
    requires
        !state.slot_values,
        !state.slot_taint,
        !state.action_payloads,
        !state.pending_actions,
        !state.pending_timers,
        !state.pending_asks,
        !state.workflow_missing,
        !state.store_missing,
        !state.action_attempts_missing,
        !state.admission_missing,
        !state.collect_states_missing,
        !state.action_contracts_missing,
        !state.action_abi_digests_missing,
    ensures
        spec_reject_unsupported_passes(state),
{
}

pub proof fn proof_workflow_source_mismatch_detected(
    has_acceptance_record: bool,
    workflow_source_matches: bool,
)
    requires
        !workflow_source_matches,
    ensures
        !spec_check_workflow_source_digest(has_acceptance_record, workflow_source_matches),
{
}

pub proof fn proof_workflow_source_no_acceptance_record_detected(
    has_acceptance_record: bool,
    workflow_source_matches: bool,
)
    requires
        !has_acceptance_record,
    ensures
        !spec_check_workflow_source_digest(has_acceptance_record, workflow_source_matches),
{
}

pub proof fn proof_compiled_ir_mismatch_detected(matches: bool)
    requires
        !matches,
    ensures
        !spec_check_compiled_ir_digest(matches),
{
}

pub proof fn proof_action_abi_mismatch_detected(matches: bool)
    requires
        !matches,
    ensures
        !spec_check_action_abi_digest(matches),
{
}

pub proof fn proof_policy_digest_mismatch_detected(matches: bool)
    requires
        !matches,
    ensures
        !spec_check_policy_digest(matches),
{
}

pub proof fn proof_verify_digests_workflow_source_only_requires_match(
    request: DigestVerificationRequest,
    workflow_source_matches: bool,
    has_acceptance_record: bool,
    compiled_ir_matches: bool,
)
    requires
        match request {
            DigestVerificationRequest::WorkflowSourceOnly { .. } => true,
            _ => false,
        },
        spec_verify_digests(
            request,
            workflow_source_matches,
            has_acceptance_record,
            compiled_ir_matches,
        ),
    ensures
        workflow_source_matches,
        has_acceptance_record,
{
    reveal(spec_verify_digests);
    reveal(spec_check_workflow_source_digest);
}

pub proof fn proof_verify_digests_workflow_and_ir_requires_both(
    request: DigestVerificationRequest,
    workflow_source_matches: bool,
    has_acceptance_record: bool,
    compiled_ir_matches: bool,
)
    requires
        match request {
            DigestVerificationRequest::WorkflowAndIr { .. } => true,
            _ => false,
        },
        spec_verify_digests(
            request,
            workflow_source_matches,
            has_acceptance_record,
            compiled_ir_matches,
        ),
    ensures
        workflow_source_matches,
        has_acceptance_record,
        compiled_ir_matches,
{
    reveal(spec_verify_digests);
    reveal(spec_check_workflow_source_digest);
    reveal(spec_check_compiled_ir_digest);
}

pub proof fn proof_verify_digests_full_requires_all(
    request: DigestVerificationRequest,
    workflow_source_matches: bool,
    has_acceptance_record: bool,
    compiled_ir_matches: bool,
)
    requires
        match request {
            DigestVerificationRequest::Full { .. } => true,
            _ => false,
        },
        spec_verify_digests(
            request,
            workflow_source_matches,
            has_acceptance_record,
            compiled_ir_matches,
        ),
    ensures
        workflow_source_matches,
        has_acceptance_record,
        compiled_ir_matches,

{
}

pub proof fn proof_verify_digests_full_action_abi_failure(
    request: DigestVerificationRequest,
    workflow_source_matches: bool,
    has_acceptance_record: bool,
    compiled_ir_matches: bool,
)
    requires
        match request {
            DigestVerificationRequest::Full { evidence, .. } => !evidence.action_abi_all_match,
            _ => false,
        },
    ensures
        !spec_verify_digests(
            request,
            workflow_source_matches,
            has_acceptance_record,
            compiled_ir_matches,
        ),
{
    reveal(spec_verify_digests);
    reveal(spec_check_action_abi_digest);
}

pub proof fn proof_verify_digests_full_policy_failure(
    request: DigestVerificationRequest,
    workflow_source_matches: bool,
    has_acceptance_record: bool,
    compiled_ir_matches: bool,
)
    requires
        match request {
            DigestVerificationRequest::Full { evidence, .. } => !evidence.policy_all_match,
            _ => false,
        },
    ensures
        !spec_verify_digests(
            request,
            workflow_source_matches,
            has_acceptance_record,
            compiled_ir_matches,
        ),
{
    reveal(spec_verify_digests);
    reveal(spec_check_policy_digest);
}

pub proof fn proof_recover_runtime_summary_empty_journal_detected(
    has_events: bool,
    summary_ok: bool,
)
    requires
        !has_events,
    ensures
        !spec_recover_runtime_summary(has_events, summary_ok),
{
}

pub proof fn proof_summary_only_never_hydrates_empty_frame()
    ensures
        !spec_summary_boundary_never_hydrates(),
{
}

pub proof fn proof_classify_seed_marks_all_full_state_missing()
    ensures
        ({
            let result = spec_classify_seed_cannot_resume(RecoveryCannotResumeState::RESUMABLE);
            &&& result.workflow_missing
            &&& result.store_missing
            &&& result.action_attempts_missing
            &&& result.admission_missing
            &&& result.collect_states_missing
            &&& result.action_contracts_missing
            &&& result.action_abi_digests_missing
        }),
{
}

pub proof fn proof_unsupported_reason_priority_slot_values(state: RecoveryCannotResumeState)
    requires
        state.slot_values,
    ensures
        spec_unsupported_reason(state) == "slot_values",
{
}

pub proof fn proof_unsupported_reason_first_match_wins(state: RecoveryCannotResumeState)
    requires
        state.slot_values,
        state.action_abi_digests_missing,
    ensures
        spec_unsupported_reason(state) == "slot_values",
{
}

pub proof fn proof_unsupported_reason_workflow_only(state: RecoveryCannotResumeState)
    requires
        !state.slot_values,
        !state.slot_taint,
        !state.action_payloads,
        !state.pending_actions,
        !state.pending_timers,
        !state.pending_asks,
        state.workflow_missing,
    ensures
        spec_unsupported_reason(state) == "workflow_missing",
{
}

pub proof fn proof_classify_seed_is_never_resumable()
    ensures
        !spec_cannot_resume_is_resumable(
            spec_classify_seed_cannot_resume(RecoveryCannotResumeState::RESUMABLE),
        ),
{
}

pub proof fn proof_parametrized_mask_store_yields_store_reason()
    ensures
        ({
            let state = production_strong::spec_mark_missing_components(
                production_strong::RecoveryCannotResumeState::RESUMABLE,
                production_strong::spec_single(production_strong::MissingRunStateComponent::Store),
            );
            &&& !production_strong::spec_is_resumable_strong(state)
            &&& production_strong::spec_unsupported_reason_strong(state) == "store_missing"
        }),
{
}

pub proof fn proof_parametrized_mask_action_attempts_yields_action_attempts_reason()
    ensures
        ({
            let state = production_strong::spec_mark_missing_components(
                production_strong::RecoveryCannotResumeState::RESUMABLE,
                production_strong::spec_single(
                    production_strong::MissingRunStateComponent::ActionAttempts,
                ),
            );
            &&& !production_strong::spec_is_resumable_strong(state)
            &&& production_strong::spec_unsupported_reason_strong(state)
                == "action_attempts_missing"
        }),
{
}

pub proof fn proof_parametrized_mask_admission_yields_admission_reason()
    ensures
        ({
            let state = production_strong::spec_mark_missing_components(
                production_strong::RecoveryCannotResumeState::RESUMABLE,
                production_strong::spec_single(
                    production_strong::MissingRunStateComponent::Admission,
                ),
            );
            &&& !production_strong::spec_is_resumable_strong(state)
            &&& production_strong::spec_unsupported_reason_strong(state) == "admission_missing"
        }),
{
}

pub proof fn proof_parametrized_mask_collect_states_yields_collect_states_reason()
    ensures
        ({
            let state = production_strong::spec_mark_missing_components(
                production_strong::RecoveryCannotResumeState::RESUMABLE,
                production_strong::spec_single(
                    production_strong::MissingRunStateComponent::CollectStates,
                ),
            );
            &&& !production_strong::spec_is_resumable_strong(state)
            &&& production_strong::spec_unsupported_reason_strong(state) == "collect_states_missing"
        }),
{
}

pub proof fn proof_parametrized_mask_action_contracts_yields_action_contracts_reason()
    ensures
        ({
            let state = production_strong::spec_mark_missing_components(
                production_strong::RecoveryCannotResumeState::RESUMABLE,
                production_strong::spec_single(
                    production_strong::MissingRunStateComponent::ActionContracts,
                ),
            );
            &&& !production_strong::spec_is_resumable_strong(state)
            &&& production_strong::spec_unsupported_reason_strong(state)
                == "action_contracts_missing"
        }),
{
}

pub proof fn proof_parametrized_mask_action_abi_digests_yields_action_abi_digests_reason()
    ensures
        ({
            let state = production_strong::spec_mark_missing_components(
                production_strong::RecoveryCannotResumeState::RESUMABLE,
                production_strong::spec_single(
                    production_strong::MissingRunStateComponent::ActionAbiDigests,
                ),
            );
            &&& !production_strong::spec_is_resumable_strong(state)
            &&& production_strong::spec_unsupported_reason_strong(state)
                == "action_abi_digests_missing"
        }),
{
}

pub proof fn proof_parametrized_mask_workflow_yields_workflow_reason()
    ensures
        ({
            let state = production_strong::spec_mark_missing_components(
                production_strong::RecoveryCannotResumeState::RESUMABLE,
                production_strong::spec_single(
                    production_strong::MissingRunStateComponent::Workflow,
                ),
            );
            &&& !production_strong::spec_is_resumable_strong(state)
            &&& production_strong::spec_unsupported_reason_strong(state) == "workflow_missing"
        }),
{
}

pub proof fn proof_parametrized_mask_all_yields_workflow_reason()
    ensures
        ({
            let state = production_strong::spec_mark_missing_components(
                production_strong::RecoveryCannotResumeState::RESUMABLE,
                production_strong::MissingRunStateComponents::ALL,
            );
            &&& !production_strong::spec_is_resumable_strong(state)
            &&& production_strong::spec_unsupported_reason_strong(state) == "workflow_missing"
        }),
{
}

pub proof fn proof_parametrized_mask_none_yields_resumable()
    ensures
        ({
            let state = production_strong::spec_mark_missing_components(
                production_strong::RecoveryCannotResumeState::RESUMABLE,
                production_strong::MissingRunStateComponents::NONE,
            );
            &&& production_strong::spec_is_resumable_strong(state)
            &&& production_strong::spec_unsupported_reason_strong(state) == "resumable"
        }),
{
}

pub proof fn proof_hydrate_run_frame_snapshot_run_mismatch_detected(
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
)
    requires
        !snapshot_run_matches,
    ensures
        !spec_hydrate_run_frame_preconditions(
            snapshot_run_matches,
            tail_events_match_run,
            tail_seq_after_snapshot,
            has_evidence,
            step_count_positive,
            slot_count_positive,
            steps_apply_ok,
            slots_apply_ok,
            pc_in_bounds,
            unsupported_passes_through_reject,
        ),
{
}

pub proof fn proof_hydrate_run_frame_zero_step_count_detected(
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
)
    requires
        !step_count_positive,
    ensures
        !spec_hydrate_run_frame_preconditions(
            snapshot_run_matches,
            tail_events_match_run,
            tail_seq_after_snapshot,
            has_evidence,
            step_count_positive,
            slot_count_positive,
            steps_apply_ok,
            slots_apply_ok,
            pc_in_bounds,
            unsupported_passes_through_reject,
        ),
{
}

pub proof fn proof_hydrate_run_frame_pc_out_of_bounds_detected(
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
)
    requires
        !pc_in_bounds,
    ensures
        !spec_hydrate_run_frame_preconditions(
            snapshot_run_matches,
            tail_events_match_run,
            tail_seq_after_snapshot,
            has_evidence,
            step_count_positive,
            slot_count_positive,
            steps_apply_ok,
            slots_apply_ok,
            pc_in_bounds,
            unsupported_passes_through_reject,
        ),
{
}

pub proof fn proof_hydrate_run_frame_unsupported_rejection_propagates(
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
)
    requires
        !unsupported_passes_through_reject,
    ensures
        !spec_hydrate_run_frame_preconditions(
            snapshot_run_matches,
            tail_events_match_run,
            tail_seq_after_snapshot,
            has_evidence,
            step_count_positive,
            slot_count_positive,
            steps_apply_ok,
            slots_apply_ok,
            pc_in_bounds,
            unsupported_passes_through_reject,
        ),
{
}

pub proof fn proof_hydrate_run_frame_all_preconditions_pass(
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
)
    requires
        snapshot_run_matches,
        tail_events_match_run,
        tail_seq_after_snapshot,
        has_evidence,
        step_count_positive,
        slot_count_positive,
        steps_apply_ok,
        slots_apply_ok,
        pc_in_bounds,
        unsupported_passes_through_reject,
    ensures
        spec_hydrate_run_frame_preconditions(
            snapshot_run_matches,
            tail_events_match_run,
            tail_seq_after_snapshot,
            has_evidence,
            step_count_positive,
            slot_count_positive,
            steps_apply_ok,
            slots_apply_ok,
            pc_in_bounds,
            unsupported_passes_through_reject,
        ),
{
}

pub open spec fn spec_runtime_collapses_to_invalid_recovery_hydration(
    error: RecoveryError,
) -> bool {
    match error {
        RecoveryError::WorkflowSourceDigestMismatch { .. } => false,
        RecoveryError::CompiledIrDigestMismatch { .. } => false,
        RecoveryError::UnsupportedFrameSeed { .. } => true,
        RecoveryError::FrameDimensionOverflow { .. } => true,
    }
}

pub proof fn proof_hydration_runtime_collapse(error: RecoveryError)
    requires
        match error {
            RecoveryError::UnsupportedFrameSeed { .. } => true,
            RecoveryError::FrameDimensionOverflow { .. } => true,
            _ => false,
        },
    ensures
        spec_runtime_collapses_to_invalid_recovery_hydration(error),
{
}

pub proof fn proof_digest_runtime_preserves_typed_error(error: RecoveryError)
    requires
        match error {
            RecoveryError::WorkflowSourceDigestMismatch { .. } => true,
            RecoveryError::CompiledIrDigestMismatch { .. } => true,
            _ => false,
        },
    ensures
        !spec_runtime_collapses_to_invalid_recovery_hydration(error),
{
}

fn main() {
}

}
