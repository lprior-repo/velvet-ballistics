use std::sync::Arc;
use vb_core::ids::RunId;
use vb_core::manual_gate::{ApproverId, GateId};

use crate::manual_gate::GateError;
use crate::shard::types::RuntimeState;

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum RuntimeError {
    SecretUnavailable,
    ShardAllocationFailed {
        requested: usize,
    },
    TraceCapacityOverflow {
        requested: usize,
    },
    QueueFull,
    PerRunQueueDepthExceeded {
        run: RunId,
        pending: u32,
        limit: u32,
    },
    RunNotFound,
    NotResumable {
        run: RunId,
        current_state: RuntimeState,
    },
    ActiveRunCapacityExceeded {
        capacity: usize,
    },
    RunAlreadyExists,
    UnsupportedOperation {
        operation: &'static str,
    },
    ShutdownInProgress,
    JournalPoisoned,
    JournalFull {
        capacity: usize,
    },
    Core {
        source: Box<vb_core::errors::CoreError>,
    },
    StorageJournalAppend {
        source: Arc<vb_storage::JournalError>,
    },
    RollbackFailed {
        operation: &'static str,
        primary: Box<RuntimeError>,
        rollback: Box<RuntimeError>,
    },
    AdmissionHeaderPersistenceFailed {
        source: Arc<vb_storage::JournalError>,
    },
    UnsupportedAsyncStrictAck,
    FramePoolUnavailable,
    InvalidActionCompletion,
    InvalidGateDecisionRecord,
    InvalidGateOpenedRecord,
    GateAlreadyOpen {
        gate: GateId,
    },
    GateNotOpen {
        gate: GateId,
    },
    GateEvaluationFailed {
        source: GateError,
    },
    GateRunNotSuspendable {
        run: RunId,
        state: RuntimeState,
    },
    GateJournalBudgetExceeded {
        gate: GateId,
    },
    GateWrongDelegate {
        gate: GateId,
        expected: ApproverId,
        actual: ApproverId,
    },
    GateRunMismatch {
        gate: GateId,
        expected: RunId,
        actual: RunId,
    },
    GateOpenBlocksResume {
        run: RunId,
        gate: GateId,
    },
    StaleAttempt {
        incoming: u16,
        current: u16,
    },
    StaleFencingToken {
        incoming: u64,
    },
    AttemptBeyondMax {
        attempt: u16,
        max: u16,
    },
    RetryBlockedOnUndrainedJournal {
        run: RunId,
    },
    InvalidTimerFire,
    UnsupportedFullRecoveryHydration,
    InvalidRecoveryHydration,
    CommandQueueCapacityExceeded {
        capacity: usize,
        max: usize,
    },
    ActiveRunCapacityZero,
    AdmissionArtifactNotFound {
        digest: vb_core::ids::WorkflowDigest,
    },
    AdmissionArtifactInvalid {
        digest: vb_core::ids::WorkflowDigest,
    },
    ResourceQuotaExceeded {
        resource: &'static str,
        requested: u64,
        available: u64,
    },
    ResourceAccountingUnderflow {
        resource: &'static str,
    },
    AdmissionArtifactDigestMismatch {
        requested: vb_core::ids::WorkflowDigest,
        found: vb_core::ids::WorkflowDigest,
    },
    AdmissionCapabilityDenied {
        action: vb_core::ids::ActionId,
        required: vb_core::capability::Capability,
        granted: vb_core::capability::CapabilitySet,
    },
    AdmissionCapabilityCountMismatch {
        required_count: usize,
        granted_count: usize,
    },
    AdmissionActionRegistryMismatch {
        digest: vb_core::ids::WorkflowDigest,
        expected_count: usize,
        submitted_count: usize,
    },
    AdmissionActionAbiDigestMismatch {
        action: vb_core::ids::ActionId,
        expected: vb_core::ids::WorkflowDigest,
        submitted: vb_core::ids::WorkflowDigest,
    },
    AdmissionArtifactStale {
        digest: vb_core::ids::WorkflowDigest,
    },
    CompatGateBlocked {
        run: RunId,
        source: vb_storage::compat::CompatError,
    },
    AdmissionDigestMismatch {
        requested: vb_core::ids::WorkflowDigest,
        record: vb_core::ids::WorkflowDigest,
        envelope: vb_core::ids::WorkflowDigest,
    },
    EncodeFailed,
    UnsupportedRuntimeJournalEventMapping {
        event_kind: &'static str,
    },
    RuntimeJournalTimestampOutOfRange {
        event_kind: &'static str,
        timestamp: u64,
    },
    ActionOutputLengthMismatch {
        declared: u32,
        actual: u32,
    },
    ActionOutputTooLarge {
        size: u32,
        max: u32,
    },
    ActionOutputBlobTooLarge {
        size: u64,
        max: u64,
    },
    ActionTaintDowngrade {
        required: vb_core::Taint,
        supplied: vb_core::Taint,
    },
    SecretResultNotAllowed,
    IpcPayloadSizeExceeded {
        size: u32,
        max: u32,
    },
    EngineDriveFailed {
        run: RunId,
        source: Box<vb_core::errors::CoreError>,
    },
    ShardNotFound {
        shard: u32,
    },
    MigrateSelf,
    UnsupportedDurabilityProfile {
        profile_debug: String,
    },
    IntrospectionEpochExhausted,
    RecoveryNotAvailable,
    RecoveryCannotResume {
        reason: String,
    },
    Recovery {
        error: String,
    },
    RuntimeInputSlotKindMismatch {
        slot: vb_core::SlotIdx,
        expected: vb_core::InputSlotKind,
        actual: vb_core::InputSlotKind,
    },
    ContractValidationError {
        action: vb_core::ids::ActionId,
        error: String,
    },
    OpenGateCapacityExceeded {
        capacity: usize,
    },
    OpenGateCapacityZero,
}

impl RuntimeError {
    #[must_use]
    pub fn is_action_ownership_refusal(&self) -> bool {
        matches!(
            self,
            Self::InvalidActionCompletion
                | Self::StaleAttempt { .. }
                | Self::StaleFencingToken { .. }
                | Self::GateOpenBlocksResume { .. }
                | Self::RunNotFound
        )
    }

    /// Recovery refusals that concern one run and leave the engine and the
    /// journal usable for every other run.
    #[must_use]
    pub fn is_run_recovery_refusal(&self) -> bool {
        matches!(
            self,
            Self::RecoveryCannotResume { .. }
                | Self::Recovery { .. }
                | Self::InvalidRecoveryHydration
                | Self::UnsupportedFullRecoveryHydration
                | Self::AdmissionArtifactNotFound { .. }
                | Self::AdmissionArtifactInvalid { .. }
                | Self::AdmissionArtifactStale { .. }
                | Self::AdmissionArtifactDigestMismatch { .. }
                | Self::AdmissionDigestMismatch { .. }
                | Self::AdmissionCapabilityDenied { .. }
                | Self::AdmissionCapabilityCountMismatch { .. }
                | Self::AdmissionActionRegistryMismatch { .. }
                | Self::AdmissionActionAbiDigestMismatch { .. }
                | Self::CompatGateBlocked { .. }
                | Self::SecretUnavailable
                | Self::ContractValidationError { .. }
                | Self::ResourceQuotaExceeded { .. }
                | Self::ActiveRunCapacityExceeded { .. }
                | Self::InvalidActionCompletion
                | Self::StaleAttempt { .. }
                | Self::StaleFencingToken { .. }
        )
    }

    /// Refusals that say the request was wrong for this run, not that the engine
    /// is broken. Whether one may be dropped also depends on the journal.
    #[must_use]
    pub fn is_delivery_refusal(&self) -> bool {
        matches!(
            self,
            Self::RunNotFound
                | Self::GateNotOpen { .. }
                | Self::GateEvaluationFailed { .. }
                | Self::GateWrongDelegate { .. }
                | Self::GateRunMismatch { .. }
                | Self::GateRunNotSuspendable { .. }
                | Self::GateJournalBudgetExceeded { .. }
                | Self::InvalidGateDecisionRecord
        )
    }
}

impl From<std::io::Error> for RuntimeError {
    fn from(_: std::io::Error) -> Self {
        RuntimeError::JournalPoisoned
    }
}

pub type RuntimeResult<T> = Result<T, RuntimeError>;

mod conversions;
mod diagnostics;
mod display;
mod equality;

#[cfg(test)]
mod tests_basic;
#[cfg(test)]
mod tests_conversion_refinement;
#[cfg(test)]
mod tests_diagnostics;
#[cfg(test)]
mod tests_equality;
