#![forbid(unsafe_code)]

use crate::events::JournalEvent;
use vb_core::workflow::LifecycleState;
mod pending;

#[derive(Debug, Clone)]
pub struct SideEffect {
    pub step: u16,
    pub action: u16,
    pub certainty: SideEffectCertainty,
}

#[derive(Debug, Clone)]
pub enum SideEffectCertainty {
    Confirmed,
    Failed,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct IncidentAnalysis {
    pub failure_found: bool,
    pub failure_code: String,
    pub failed_at_step: Option<u16>,
    pub side_effects: Vec<SideEffect>,
}

pub fn analyze_incident_events(events: &[JournalEvent]) -> IncidentAnalysis {
    let mut failure_found = false;
    let mut failure_code = String::new();
    let mut failed_at_step: Option<u16> = None;
    let mut side_effects: Vec<SideEffect> = Vec::new();
    let mut last_step_started: Option<u16> = None;
    let mut pending = pending::Pending::default();

    for event in events {
        pending.observe(event, &mut side_effects);
        match event {
            JournalEvent::StepStarted { step, .. } => {
                last_step_started = Some(step.get());
            }
            JournalEvent::ActionCompletedEvent { step, action, .. } => {
                side_effects.push(SideEffect {
                    step: step.get(),
                    action: action.get(),
                    certainty: SideEffectCertainty::Confirmed,
                });
            }
            JournalEvent::ActionCompletedEnvelope { ticket, .. } => {
                side_effects.push(SideEffect {
                    step: ticket.step.get(),
                    action: ticket.action.get(),
                    certainty: SideEffectCertainty::Confirmed,
                });
            }
            JournalEvent::ActionAbandoned { ticket, .. } => {
                side_effects.push(SideEffect {
                    step: ticket.step.get(),
                    action: ticket.action.get(),
                    certainty: SideEffectCertainty::Unknown,
                });
            }
            JournalEvent::ActionFailedEvent { step, action, .. } => {
                side_effects.push(SideEffect {
                    step: step.get(),
                    action: action.get(),
                    certainty: SideEffectCertainty::Failed,
                });
            }
            JournalEvent::StepFailed { step, .. } => {
                failure_found = true;
                failure_code = "StepFailed".to_string();
                failed_at_step = Some(step.get());
            }
            JournalEvent::RunFailedEvent { .. } => {
                failure_found = true;
                failure_code = "RunFailed".to_string();
                failed_at_step = last_step_started;
            }
            JournalEvent::RunCancelled { .. } => {
                failure_found = true;
                failure_code = "RunCancelled".to_string();
                failed_at_step = last_step_started;
            }
            JournalEvent::RunKilled { .. } => {
                failure_found = true;
                failure_code = "RunKilled".to_string();
                failed_at_step = last_step_started;
            }
            _ => {}
        }
    }

    IncidentAnalysis {
        failure_found,
        failure_code,
        failed_at_step,
        side_effects,
    }
}

pub fn build_repair_hints(
    failure_code: &str,
    side_effects: &[SideEffect],
    failed_at_step: Option<u16>,
) -> Vec<String> {
    let mut hints: Vec<String> = Vec::new();
    let unknown = side_effects
        .iter()
        .any(|effect| matches!(effect.certainty, SideEffectCertainty::Unknown));
    if unknown {
        hints.push(
            "check the external system for abandoned actions before retry or compensation".into(),
        );
    }
    let confirmed = side_effects
        .iter()
        .any(|effect| matches!(effect.certainty, SideEffectCertainty::Confirmed));

    match failure_code {
        "RunFailed" | "StepFailed" => {
            hints.push("investigate step output and engine logs for the failed step".to_string());
            if confirmed {
                hints.push(
                    "review side effects that completed before failure for compensating actions"
                        .to_string(),
                );
            }
            if !unknown && let Some(step) = failed_at_step {
                hints.push(format!(
                    "consider retry from step {step} using the retry command"
                ));
            }
        }
        "RunCancelled" | "RunKilled" => {
            hints.push(if failure_code == "RunKilled" {
                "run was killed; check why it was stopped before taking further action".into()
            } else {
                "run was cancelled; check if cancellation was intentional".into()
            });
            if confirmed {
                hints.push("review completed side effects for partial cleanup needs".to_string());
            }
        }
        _ => {}
    }

    hints
}

#[must_use]
pub fn lifecycle_state_to_inspect_status(state: LifecycleState) -> &'static str {
    match state {
        LifecycleState::Cancelled => "cancelled",
        LifecycleState::Completed => "finished",
        LifecycleState::Failed => "failed",
        LifecycleState::Pending | LifecycleState::Active | LifecycleState::WaitingAnswer => {
            "running"
        }
        _ => "running",
    }
}

#[must_use]
pub fn derive_lifecycle_state_from_events(events: &[JournalEvent]) -> LifecycleState {
    latest_lifecycle_event(events).map_or(LifecycleState::Pending, event_to_lifecycle)
}

#[must_use]
pub fn latest_lifecycle_event(events: &[JournalEvent]) -> Option<&JournalEvent> {
    events
        .iter()
        .rev()
        .find(|event| is_lifecycle_affecting(event))
}

// A retry checkpoint stands behind the row that failed its run and starts nothing by itself.
#[inline]
fn is_lifecycle_affecting(event: &JournalEvent) -> bool {
    crate::event_route::affects_state(
        matches!(
            event,
            JournalEvent::PolicyDecisionEvent { .. }
                | JournalEvent::GateDecisionEvent { .. }
                | JournalEvent::GateOpenedEvent { .. }
                | JournalEvent::GateOpenedBoundEvent { .. }
                | JournalEvent::GateDecisionBoundEvent { .. }
                | JournalEvent::CompatibilityDecisionEvent { .. }
                | JournalEvent::RetryCheckpoint { .. }
        ),
        matches!(event, JournalEvent::SuspensionDeadlineEvent { .. }),
        matches!(event, JournalEvent::TenantAdmissionEvent { .. }),
        matches!(event, JournalEvent::RunContinuation { .. }),
    )
}

#[must_use]
pub fn event_to_lifecycle(event: &JournalEvent) -> LifecycleState {
    match event {
        JournalEvent::RunContinuation { .. } => LifecycleState::Active,
        JournalEvent::RunAccepted { .. } => LifecycleState::Active,
        JournalEvent::RunAdmission { .. } => LifecycleState::Active,
        JournalEvent::RunAdmissionBudget { .. } => LifecycleState::Active,
        JournalEvent::RetryCheckpoint { .. } => LifecycleState::Active,
        JournalEvent::StepStarted { .. } => LifecycleState::Active,
        JournalEvent::StepSucceeded { .. } => LifecycleState::Active,
        JournalEvent::StepFailed { .. } => LifecycleState::Failed,
        JournalEvent::ActionScheduled { .. } => LifecycleState::Active,
        JournalEvent::ActionScheduledTicket { .. } => LifecycleState::Active,
        JournalEvent::ActionCompletedEvent { .. } => LifecycleState::Active,
        JournalEvent::ActionCompletedEnvelope { .. } => LifecycleState::Active,
        JournalEvent::ActionAbandoned { .. } => LifecycleState::Cancelled,
        JournalEvent::ActionFailedEvent { .. } => LifecycleState::Failed,
        JournalEvent::SlotWrittenEvent { .. } => LifecycleState::Active,
        JournalEvent::RetryTimerScheduled { .. } => LifecycleState::WaitingAnswer,
        JournalEvent::WaitScheduledEvent { .. } => LifecycleState::WaitingAnswer,
        JournalEvent::AskScheduledEvent { .. } => LifecycleState::WaitingAnswer,
        JournalEvent::AskAnsweredEvent { .. } => LifecycleState::WaitingAnswer,
        JournalEvent::WaitResolvedEvent { .. } => LifecycleState::Active,
        JournalEvent::RetryScheduledEvent { .. } => LifecycleState::Active,
        JournalEvent::RunCancelled { .. } => LifecycleState::Cancelled,
        JournalEvent::RunKilled { .. } => LifecycleState::Cancelled,
        JournalEvent::RunFinished { .. } => LifecycleState::Completed,
        JournalEvent::RunFailedEvent { .. } => LifecycleState::Failed,
        JournalEvent::RunResumed { .. } => LifecycleState::Active,
        JournalEvent::RunRetried { .. } => LifecycleState::Active,
        JournalEvent::RunAnswered { .. } => LifecycleState::Active,
        JournalEvent::AskTimedOutEvent { .. } => LifecycleState::Active,
        JournalEvent::PolicyDecisionEvent { .. } => LifecycleState::Active,
        JournalEvent::GateDecisionEvent { .. } => LifecycleState::Active,
        JournalEvent::GateOpenedEvent { .. } => LifecycleState::Active,
        JournalEvent::GateOpenedBoundEvent { .. } => LifecycleState::Active,
        JournalEvent::GateDecisionBoundEvent { .. } => LifecycleState::Active,
        JournalEvent::CompatibilityDecisionEvent { .. } => LifecycleState::Active,
        JournalEvent::TenantAdmissionEvent { .. } => LifecycleState::Active,
        JournalEvent::RunBudgetOriginEvent { .. } => LifecycleState::Active,
        JournalEvent::SuspensionDeadlineEvent { .. } => LifecycleState::Active,
    }
}

#[cfg(test)]
mod tests;
