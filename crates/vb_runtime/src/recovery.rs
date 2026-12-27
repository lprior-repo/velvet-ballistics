#![forbid(unsafe_code)]

mod frame;
mod full;
mod input_binding;
mod product;

use vb_core::frame::RunFrame;
use vb_storage::recovery::{
    RecoveryCannotResumeState, RecoveryFrameSeed, RecoveryFrameSeedProduct, RecoveryHydration,
    RecoveryRuntimeSummary, UnsupportedRecoveryState,
};

pub use full::{
    NonResumableRecoveryProduct, RecoveredOpenAsk, RecoveredRunBoundary, RecoveredRunBoundaryKind,
    RecoveredTimerSuspension, ResumableRecoveryProduct, RuntimeRecoveryProduct,
    SummaryRecoveryProduct, current_run_attempt,
};
pub(crate) use full::{
    RecoveredAdmissionContext, RecoveredAdmissionEvidence, RecoveredFrameCounters,
    RecoveredPendingActionTicket, RecoveredRetryTimer, ResumableRecoveryParts,
    action_abi_digests_from_contracts, action_contract_abi_digest, classify_full_recovery_resume,
    handler_route_for_failure, hydrate_frame_for_full_recovery_with_inputs,
    pending_action_ticket_from_events, recovered_run_boundary_from_seed,
    restore_completed_step_continuation, restore_routed_action_failure, run_is_currently_terminal,
    validate_recovered_admission_evidence, validate_replayed_action_abi_events,
};

pub(crate) use input_binding::{RecoveredRetainedInputs, load_retained_inputs_for_recovery};
pub use input_binding::{
    admission_is_new_bound, validate_input_record_artifact, validate_input_record_binding,
    validate_input_record_workflow,
};

use crate::{RuntimeError, RuntimeResult};
use product::DurableFrameRecoveryProduct;

mod accounting;
#[cfg(test)]
mod admission_prefix_model;
pub(crate) use accounting::{
    hydrate_run_tenant, recover_action_attempts, recover_admission_accounting,
    recover_highest_fencing_token, recover_journal_bytes_written, recover_run_budget_origin,
    resolve_run_started_millis, validate_lifetime_budget,
    validate_recovered_lifetime_at_wall_clock, validate_terminal_budget_origin,
};

#[cfg(test)]
pub(crate) use accounting::{hydrate_run_budget_origin, validate_recovered_lifetime};
#[cfg(test)]
pub(crate) use full::validate_current_admission;

#[must_use]
pub fn hydrate_run_admission_from_events(
    events: &[vb_storage::JournalEvent],
) -> Option<crate::admission::RunAdmission> {
    let admission = budgeted_admission(input_binding::current_admission_event(events)?)?;
    let decision = events.iter().find_map(|event| match event {
        vb_storage::JournalEvent::CompatibilityDecisionEvent { run, decision, .. }
            if *run == admission.run_id()
                && decision.boundary == vb_storage::compat::CompatBoundary::IrVersion =>
        {
            Some(*decision)
        }
        _ => None,
    });
    Some(match decision {
        Some(decision) => admission.with_ir_compat_decision(decision),
        None => admission,
    })
}

fn budgeted_admission(event: &vb_storage::JournalEvent) -> Option<crate::admission::RunAdmission> {
    let vb_storage::JournalEvent::RunAdmissionBudget {
        run,
        artifact_digest,
        input_digest: vb_storage::RunInputBinding::Digest(input_digest),
        policy_pin: vb_storage::RunPolicyPin::Pinned(policy_pin),
        granted_capabilities,
        policy,
        budget,
        ..
    } = event
    else {
        return None;
    };
    Some(
        crate::admission::RunAdmission::with_budget(
            *artifact_digest,
            *run,
            granted_capabilities.clone(),
            *policy,
            *budget,
        )
        .with_policy_pin(vb_storage::RunPolicyPin::Pinned(*policy_pin))
        .with_input_digest(vb_storage::RunInputBinding::Digest(*input_digest)),
    )
}

pub trait RuntimeRecoveryBoundary {
    fn summary(&self) -> RecoveryRuntimeSummary;

    fn resume_status(&self) -> RecoveryResumeStatus;

    fn hydrate_run_frame(&self) -> RuntimeResult<RunFrame>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryResumeStatus {
    CannotResume(RecoveryCannotResumeState),
    SummaryOnly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableFrameRecoveryBoundary {
    product: DurableFrameRecoveryProduct,
}

impl DurableFrameRecoveryBoundary {
    #[must_use]
    pub fn from_seed(seed: RecoveryFrameSeed) -> Self {
        Self {
            product: DurableFrameRecoveryProduct::from_seed(seed),
        }
    }

    #[must_use]
    pub fn from_product(product: RecoveryFrameSeedProduct) -> Self {
        Self {
            product: DurableFrameRecoveryProduct::from_product(product),
        }
    }

    #[must_use]
    pub fn unsupported_state(&self) -> UnsupportedRecoveryState {
        self.product.unsupported_state()
    }

    #[must_use]
    pub fn cannot_resume_state(&self) -> RecoveryCannotResumeState {
        self.product.cannot_resume_state()
    }
}

impl RuntimeRecoveryBoundary for DurableFrameRecoveryBoundary {
    fn summary(&self) -> RecoveryRuntimeSummary {
        self.product.summary()
    }

    fn resume_status(&self) -> RecoveryResumeStatus {
        self.product.resume_status()
    }

    fn hydrate_run_frame(&self) -> RuntimeResult<RunFrame> {
        self.product.hydrate_run_frame()
    }
}

pub fn recovery_boundary_from_hydration(
    hydration: RecoveryHydration,
) -> Box<dyn RuntimeRecoveryBoundary> {
    let summary = hydration.summary();
    match hydration {
        RecoveryHydration::Summary(summary) => Box::new(SummaryRecoveryBoundary { summary }),
        RecoveryHydration::FrameSeed(product) => {
            Box::new(DurableFrameRecoveryBoundary::from_product(product))
        }
        _ => Box::new(SummaryRecoveryBoundary { summary }),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SummaryRecoveryBoundary {
    summary: RecoveryRuntimeSummary,
}

impl SummaryRecoveryBoundary {
    #[must_use]
    pub const fn from_summary(summary: RecoveryRuntimeSummary) -> Self {
        Self { summary }
    }
}

impl RuntimeRecoveryBoundary for SummaryRecoveryBoundary {
    fn summary(&self) -> RecoveryRuntimeSummary {
        self.summary
    }

    fn resume_status(&self) -> RecoveryResumeStatus {
        RecoveryResumeStatus::SummaryOnly
    }

    fn hydrate_run_frame(&self) -> RuntimeResult<RunFrame> {
        Err(RuntimeError::UnsupportedFullRecoveryHydration)
    }
}

#[cfg(test)]
#[path = "recovery/tests.rs"]
mod tests;
