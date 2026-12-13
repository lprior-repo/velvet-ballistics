#![forbid(unsafe_code)]

use vb_core::ids::{RunId, StepIdx};
use vb_storage::JournalEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryAttemptPlan {
    run: RunId,
    step: StepIdx,
    failed_attempt: u16,
    next_attempt: u16,
}

impl RetryAttemptPlan {
    pub fn from_failed_events(
        run: RunId,
        step: StepIdx,
        events: &[JournalEvent],
    ) -> Result<Self, RetryAttemptError> {
        validate_failure_suffix(run, step, events)?;
        let failed_attempt = attempt_for_step(run, step, events)?;
        let next_attempt =
            failed_attempt
                .checked_add(1)
                .ok_or(RetryAttemptError::AttemptOverflow {
                    attempt: failed_attempt,
                })?;
        Ok(Self {
            run,
            step,
            failed_attempt,
            next_attempt,
        })
    }

    #[must_use]
    pub const fn run(self) -> RunId {
        self.run
    }

    #[must_use]
    pub const fn step(self) -> StepIdx {
        self.step
    }

    #[must_use]
    pub const fn failed_attempt(self) -> u16 {
        self.failed_attempt
    }

    #[must_use]
    pub const fn next_attempt(self) -> u16 {
        self.next_attempt
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryAttemptError {
    RunNotFailed,
    RunMismatch,
    FailedStepMissing { step: StepIdx },
    AttemptOverflow { attempt: u16 },
}

impl std::fmt::Display for RetryAttemptError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RunNotFailed => formatter.write_str("run is not durably failed"),
            Self::RunMismatch => formatter.write_str("retry journal contains another run"),
            Self::FailedStepMissing { step } => {
                write!(formatter, "no failed attempt evidence for step {step:?}")
            }
            Self::AttemptOverflow { attempt } => {
                write!(formatter, "retry attempt {attempt} cannot be incremented")
            }
        }
    }
}

impl std::error::Error for RetryAttemptError {}

fn validate_failure_suffix(
    run: RunId,
    step: StepIdx,
    events: &[JournalEvent],
) -> Result<(), RetryAttemptError> {
    if events.iter().any(|event| event.run_id() != run) {
        return Err(RetryAttemptError::RunMismatch);
    }
    let latest_attempt = events
        .iter()
        .filter_map(JournalEvent::attempt)
        .max()
        .unwrap_or(1);
    match events.last() {
        Some(JournalEvent::RunFailedEvent { attempt, .. }) if *attempt == latest_attempt => Ok(()),
        Some(JournalEvent::StepFailed {
            step: failed_step, ..
        }) if *failed_step == step => Err(RetryAttemptError::RunNotFailed),
        _ => Err(RetryAttemptError::RunNotFailed),
    }
}

fn attempt_for_step(
    run: RunId,
    step: StepIdx,
    events: &[JournalEvent],
) -> Result<u16, RetryAttemptError> {
    let run_attempt = events
        .iter()
        .filter_map(JournalEvent::attempt)
        .max()
        .unwrap_or(1);
    let latest = events
        .iter()
        .filter_map(|event| step_attempt_for_run(event, run, step, run_attempt))
        .max();
    latest.ok_or(RetryAttemptError::FailedStepMissing { step })
}

fn step_attempt_for_run(
    event: &JournalEvent,
    run: RunId,
    step: StepIdx,
    current_attempt: u16,
) -> Option<u16> {
    let (event_run, event_step, attempt) = step_attempt_event(event)?;
    (event_run == run && event_step == step && attempt == current_attempt).then_some(attempt)
}

fn step_attempt_event(event: &JournalEvent) -> Option<(RunId, StepIdx, u16)> {
    match event {
        JournalEvent::StepStarted {
            run: event_run,
            step: event_step,
            attempt,
            ..
        }
        | JournalEvent::StepFailed {
            run: event_run,
            step: event_step,
            attempt,
            ..
        }
        | JournalEvent::ActionFailedEvent {
            run: event_run,
            step: event_step,
            attempt,
            ..
        }
        | JournalEvent::RetryScheduledEvent {
            run: event_run,
            step: event_step,
            attempt,
            ..
        } => Some((*event_run, *event_step, *attempt)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "retry/tests.rs"]
mod tests;
