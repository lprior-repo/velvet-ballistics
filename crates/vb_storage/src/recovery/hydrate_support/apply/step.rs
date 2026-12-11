use super::ApplyOutcome;
use crate::JournalEvent;
use crate::recovery::types::{RecoveryError, RecoveryResult};

pub(super) fn apply_step_lifecycle(
    frame: &mut vb_core::RunFrame,
    event: &JournalEvent,
) -> RecoveryResult<ApplyOutcome> {
    match event {
        JournalEvent::StepStarted { step, .. } => {
            frame
                .mark_running(*step)
                .map_err(|_e| RecoveryError::ReplayDivergence {
                    step: *step,
                    detail: "mark_running failed".to_owned(),
                })?;
            Ok(ApplyOutcome::Executed)
        }
        JournalEvent::StepSucceeded { step, .. } => {
            frame
                .mark_succeeded(*step)
                .map_err(|_e| RecoveryError::ReplayDivergence {
                    step: *step,
                    detail: "mark_succeeded failed".to_owned(),
                })?;
            Ok(ApplyOutcome::Executed)
        }
        JournalEvent::StepFailed { step, .. } => {
            frame
                .mark_failed(*step)
                .map_err(|_e| RecoveryError::ReplayDivergence {
                    step: *step,
                    detail: "mark_failed failed".to_owned(),
                })?;
            Ok(ApplyOutcome::Executed)
        }
        _ => Ok(ApplyOutcome::NotApplicable),
    }
}
