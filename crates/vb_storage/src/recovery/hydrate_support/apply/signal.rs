use super::ApplyOutcome;
use crate::JournalEvent;
use crate::recovery::types::{RecoveryError, RecoveryResult};

pub(super) fn apply_signal_event(
    frame: &mut vb_core::RunFrame,
    event: &JournalEvent,
) -> RecoveryResult<ApplyOutcome> {
    match event {
        JournalEvent::WaitScheduledEvent { step, .. } => apply_signal_wait(frame, *step),
        JournalEvent::AskScheduledEvent { step, .. } => apply_signal_ask(frame, *step),
        JournalEvent::AskTimedOutEvent { step, .. } => apply_signal_ask_timeout(frame, *step),
        _ => Ok(ApplyOutcome::NotApplicable),
    }
}

fn apply_signal_wait(
    frame: &mut vb_core::RunFrame,
    step: vb_core::StepIdx,
) -> RecoveryResult<ApplyOutcome> {
    ensure_step_running(frame, step, "waiting")?;
    frame
        .mark_waiting(step)
        .map_err(|_e| RecoveryError::ReplayDivergence {
            step,
            detail: "mark_waiting failed".to_owned(),
        })?;
    Ok(ApplyOutcome::Executed)
}

fn apply_signal_ask(
    frame: &mut vb_core::RunFrame,
    step: vb_core::StepIdx,
) -> RecoveryResult<ApplyOutcome> {
    ensure_step_running(frame, step, "asking")?;
    frame
        .mark_asking(step)
        .map_err(|_e| RecoveryError::ReplayDivergence {
            step,
            detail: "mark_asking failed".to_owned(),
        })?;
    Ok(ApplyOutcome::Executed)
}

fn apply_signal_ask_timeout(
    frame: &mut vb_core::RunFrame,
    step: vb_core::StepIdx,
) -> RecoveryResult<ApplyOutcome> {
    frame
        .mark_running(step)
        .and_then(|()| frame.mark_failed(step))
        .map_err(|_e| RecoveryError::ReplayDivergence {
            step,
            detail: "could not mark timed-out Ask failed".to_owned(),
        })?;
    Ok(ApplyOutcome::Executed)
}

fn ensure_step_running(
    frame: &mut vb_core::RunFrame,
    step: vb_core::StepIdx,
    context: &str,
) -> RecoveryResult<()> {
    let current = frame
        .step_state(step)
        .map_err(|_| RecoveryError::ReplayDivergence {
            step,
            detail: "step_state read failed".to_owned(),
        })?;
    if current == vb_core::StepState::Pending {
        frame
            .mark_running(step)
            .map_err(|_e| RecoveryError::ReplayDivergence {
                step,
                detail: format!("mark_running before {context} failed"),
            })?;
    }
    Ok(())
}
