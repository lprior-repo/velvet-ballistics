#![forbid(unsafe_code)]

use core::num::NonZeroU16;

use serde::{Deserialize, Serialize};
use vb_core::action::ActionContract;
use vb_core::frame::{CheckpointStepState, RunFrame, RunFrameCheckpointV1};
use vb_core::ids::{RunId, StepIdx, WorkflowDigest};
use vb_core::value_store::{ValueStore, ValueStoreCheckpointV1};
use vb_core::workflow::CompiledWorkflow;

use crate::admission::RunAdmission;
use crate::primitives::collect::{CollectStates, CollectStatesCheckpointV1};
use crate::shard::types::RunState;

mod admission_owner;
mod image_identity;
mod retry_guard;
#[path = "run_checkpoint/support.rs"]
mod support;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunCheckpointV1 {
    pub version: u16,
    pub run_id: RunId,
    pub artifact_digest: WorkflowDigest,
    pub workflow_digest: WorkflowDigest,
    pub run_attempt: NonZeroU16,
    pub retry_step: StepIdx,
    pub prior_seq: u64,
    pub frame: RunFrameCheckpointV1,
    pub value_store: ValueStoreCheckpointV1,
    pub action_attempts: Box<[u16]>,
    pub admission: Option<RunAdmission>,
    pub run_started_millis: Option<u64>,
    pub collect_states: CollectStatesCheckpointV1,
    pub journal_bytes_written: u64,
    pub action_contracts: Box<[ActionContract]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RunCheckpointV1Error {
    #[error("unsupported runtime checkpoint version")]
    UnsupportedVersion,
    #[error("checkpoint frame belongs to a different run")]
    RunIdentityMismatch,
    #[error("checkpoint admission belongs to a different run")]
    AdmissionRunMismatch,
    #[error("retry checkpoint has no accepted admission authority")]
    MissingAdmissionAuthority,
    #[error("checkpoint admission has a different artifact digest")]
    ArtifactIdentityMismatch,
    #[error("checkpoint workflow digest mismatch")]
    WorkflowIdentityMismatch,
    #[error("checkpoint frame dimensions differ from the workflow")]
    FrameDimensionsMismatch,
    #[error("checkpoint retry step is not the failed step")]
    RetryStepMismatch,
    #[error("checkpoint action attempt count differs from frame step count")]
    ActionAttemptCountMismatch,
    #[error("checkpoint action contracts differ from accepted artifact")]
    ActionContractsMismatch,
    #[error("checkpoint action attempt counter overflow")]
    ActionAttemptOverflow,
    #[error("nested checkpoint validation failed")]
    InvalidNestedState,
    #[error("checkpoint payload decode failed")]
    DecodeError,
}

impl RunCheckpointV1 {
    pub fn capture(
        run_id: RunId,
        artifact_digest: WorkflowDigest,
        run_attempt: NonZeroU16,
        retry_step: StepIdx,
        prior_seq: u64,
        state: &RunState,
    ) -> Result<Self, RunCheckpointV1Error> {
        support::validate_capture_run(state, run_id)?;
        support::validate_capture_admission(state, run_id, artifact_digest)?;
        let (frame, action_attempts) = support::failed_retry_frame(state, retry_step)?;
        capture_checkpoint(
            CheckpointCapture {
                run_id,
                artifact_digest,
                run_attempt,
                retry_step,
                prior_seq,
                state,
            },
            frame,
            action_attempts,
        )
    }

    pub fn validate_against(
        &self,
        workflow: &CompiledWorkflow,
        artifact_digest: WorkflowDigest,
        accepted_action_contracts: &[ActionContract],
    ) -> Result<(), RunCheckpointV1Error> {
        support::validate_checkpoint_identity(self, workflow, artifact_digest)?;
        support::validate_checkpoint_retry_authority(self, accepted_action_contracts)?;
        support::validate_checkpoint_nested_state(self, workflow)
    }

    /// Operator redrive starts a fresh budget for the failed step only.
    pub fn restore(
        self,
        workflow: CompiledWorkflow,
        artifact_digest: WorkflowDigest,
        accepted_action_contracts: &[ActionContract],
    ) -> Result<(RunState, NonZeroU16, StepIdx, u64), RunCheckpointV1Error> {
        let run_attempt = self.run_attempt;
        let retry_step = self.retry_step;
        let prior_seq = self.prior_seq;
        let mut state =
            self.restore_continuation(workflow, artifact_digest, accepted_action_contracts)?;
        *state
            .action_attempts
            .get_mut(retry_step.as_usize())
            .ok_or(RunCheckpointV1Error::ActionAttemptCountMismatch)? = 0;
        Ok((state, run_attempt, retry_step, prior_seq))
    }

    /// A delayed retry already reserved its next attempt before writing the timer.
    pub(crate) fn restore_continuation(
        self,
        workflow: CompiledWorkflow,
        artifact_digest: WorkflowDigest,
        accepted_action_contracts: &[ActionContract],
    ) -> Result<RunState, RunCheckpointV1Error> {
        self.validate_against(&workflow, artifact_digest, accepted_action_contracts)?;
        support::restore_checkpoint_state(self, workflow)
    }
}

#[derive(Clone, Copy)]
struct CheckpointCapture<'a> {
    run_id: RunId,
    artifact_digest: WorkflowDigest,
    run_attempt: NonZeroU16,
    retry_step: StepIdx,
    prior_seq: u64,
    state: &'a RunState,
}

fn capture_checkpoint(
    capture: CheckpointCapture<'_>,
    frame: RunFrameCheckpointV1,
    action_attempts: Box<[u16]>,
) -> Result<RunCheckpointV1, RunCheckpointV1Error> {
    let checkpoint = checkpoint_from_capture(capture, frame, action_attempts);
    checkpoint.validate_against(
        &capture.state.workflow,
        capture.artifact_digest,
        &capture.state.action_contracts,
    )?;
    Ok(checkpoint)
}

fn checkpoint_from_capture(
    capture: CheckpointCapture<'_>,
    frame: RunFrameCheckpointV1,
    action_attempts: Box<[u16]>,
) -> RunCheckpointV1 {
    RunCheckpointV1 {
        version: 3,
        run_id: capture.run_id,
        artifact_digest: capture.artifact_digest,
        workflow_digest: capture.state.workflow.digest(),
        run_attempt: capture.run_attempt,
        retry_step: capture.retry_step,
        prior_seq: capture.prior_seq,
        frame,
        value_store: capture.state.store.checkpoint_v1(),
        action_attempts,
        admission: capture.state.admission.clone(),
        run_started_millis: capture.state.run_started_millis,
        collect_states: capture.state.collect_states.checkpoint_v1(),
        journal_bytes_written: capture.state.journal_bytes_written,
        action_contracts: capture.state.action_contracts.clone(),
    }
}

fn validate_admission(
    admission: &RunAdmission,
    run_id: RunId,
    artifact_digest: WorkflowDigest,
) -> Result<(), RunCheckpointV1Error> {
    use admission_owner::Owner;
    match admission_owner::bind(
        admission.run_id().get(),
        run_id.get(),
        admission.artifact_digest() == artifact_digest,
    ) {
        Owner::ForeignRun => Err(RunCheckpointV1Error::AdmissionRunMismatch),
        Owner::ForeignArtifact => Err(RunCheckpointV1Error::ArtifactIdentityMismatch),
        Owner::Bound => Ok(()),
    }
}

pub fn decode_checkpoint_payload(payload: &[u8]) -> Result<RunCheckpointV1, RunCheckpointV1Error> {
    if payload.is_empty() {
        return Err(RunCheckpointV1Error::UnsupportedVersion);
    }
    let mut decoder = postcard::Deserializer::from_bytes(payload);
    let version: u16 = serde::Deserialize::deserialize(&mut decoder)
        .map_err(|_| RunCheckpointV1Error::UnsupportedVersion)?;
    match version {
        1 | 2 => Err(RunCheckpointV1Error::UnsupportedVersion),
        3 => {
            let (decoded, rest) = postcard::take_from_bytes::<RunCheckpointV1>(payload)
                .map_err(|_| RunCheckpointV1Error::DecodeError)?;
            if !rest.is_empty() {
                return Err(RunCheckpointV1Error::DecodeError);
            }
            Ok(decoded)
        }
        _ => Err(RunCheckpointV1Error::UnsupportedVersion),
    }
}
