const CALLS: [&str; 1] = ["retry_guard::position"];

#[path = "crates/vb_runtime/src/run_checkpoint/support.rs"]
mod support {
    pub(super) fn validate_checkpoint_retry_authority(
        checkpoint: &RunCheckpointV1,
        accepted_action_contracts: &[ActionContract],
    ) -> Result<(), RunCheckpointV1Error> {
        let retry_index = usize::from(checkpoint.retry_step.get());
        match retry_guard::position(
            checkpoint.frame.states.get(retry_index) == Some(&CheckpointStepState::Pending),
            checkpoint.frame.pc.get(),
            checkpoint.retry_step.get(),
            checkpoint.action_attempts.len(),
            checkpoint.frame.states.len(),
        ) {
            retry_guard::Position::WrongStep => {
                return Err(RunCheckpointV1Error::RetryStepMismatch);
            }
            retry_guard::Position::WrongCount => {
                return Err(RunCheckpointV1Error::ActionAttemptCountMismatch);
            }
            retry_guard::Position::CheckAdmission => {}
        }
        let admission = checkpoint
            .admission
            .as_ref()
            .ok_or(RunCheckpointV1Error::MissingAdmissionAuthority)?;
        super::validate_admission(admission, checkpoint.run_id, checkpoint.artifact_digest)?;
        if checkpoint.action_contracts.as_ref() != accepted_action_contracts {
            return Err(RunCheckpointV1Error::ActionContractsMismatch);
        }
        Ok(())
    }
}
