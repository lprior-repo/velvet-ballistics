#![forbid(unsafe_code)]

#[path = "../action_record_kernel.rs"]
mod action_record_kernel;
mod recovery_scheduled_match;
mod resolution;
#[cfg(test)]
mod scheduled_match_tests;

use super::{RecoveryError, RecoveryResult};
use crate::EventSeq;
use action_record_kernel::Verdict;
use vb_core::{ActionId, ActionTicket, RunId, SlotIdx, StepIdx, Taint, WorkflowDigest};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RunSnapshot {
    pub run: RunId,
    pub seq: EventSeq,
    pub workflow: WorkflowDigest,
    pub slots: Vec<u8>,
    pub taint: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ActionReplayTracker {
    scheduled_tickets: std::collections::HashMap<(ActionId, StepIdx), ActionScheduleEvidence>,
    completed: std::collections::HashSet<(ActionId, StepIdx)>,
    failed: std::collections::HashSet<(ActionId, StepIdx)>,
    retry_attempts: std::collections::HashMap<(ActionId, StepIdx), u16>,
    completed_envelopes: std::collections::HashMap<(ActionId, StepIdx), ActionCompletionEvidence>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ActionScheduleEvidence {
    ticket: ActionTicket,
    input: SlotIdx,
    output: SlotIdx,
    action_abi_digest: WorkflowDigest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ActionCompletionEvidence {
    ticket: ActionTicket,
    output: SlotIdx,
    encoded_len: u32,
    taint: Taint,
    value_digest: [u8; 32],
    action_abi_digest: WorkflowDigest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActionReplayEffect {
    Apply,
    Duplicate,
}

impl ActionReplayTracker {
    #[must_use]
    pub fn new() -> Self {
        Self {
            scheduled_tickets: std::collections::HashMap::new(),
            completed: std::collections::HashSet::new(),
            failed: std::collections::HashSet::new(),
            retry_attempts: std::collections::HashMap::new(),
            completed_envelopes: std::collections::HashMap::new(),
        }
    }

    pub(crate) fn mark_scheduled_ticket_effect(
        &mut self,
        ticket: ActionTicket,
        input: SlotIdx,
        output: SlotIdx,
        action_abi_digest: WorkflowDigest,
    ) -> RecoveryResult<ActionReplayEffect> {
        let key = (ticket.action, ticket.step);
        self.consume_retry(ticket, input, output, action_abi_digest)?;
        let evidence = ActionScheduleEvidence {
            ticket,
            input,
            output,
            action_abi_digest,
        };
        let held = action_record_kernel::compare(
            self.scheduled_tickets
                .get(&key)
                .map(|existing| *existing == evidence),
        );
        let resolved = self.is_resolved(ticket.action, ticket.step);
        let verdict = action_record_kernel::schedule(resolved, held);
        if verdict == Verdict::Apply {
            self.scheduled_tickets.insert(key, evidence);
        }
        effect(verdict, ticket, "divergent action schedule ticket")
    }

    pub(crate) fn require_scheduled_ticket(
        &self,
        ticket: ActionTicket,
        output: SlotIdx,
        action_abi_digest: WorkflowDigest,
    ) -> RecoveryResult<()> {
        let key = (ticket.action, ticket.step);
        let evidence = self.scheduled_tickets.get(&key).map(|held| {
            (
                held.ticket == ticket,
                held.output == output,
                held.action_abi_digest == action_abi_digest,
            )
        });
        match recovery_scheduled_match::completion(evidence) {
            Some(true) => Ok(()),
            Some(false) => Err(RecoveryError::ReplayDivergence {
                step: ticket.step,
                detail: String::from("action completion envelope does not match schedule ticket"),
            }),
            None => Err(RecoveryError::ReplayDivergence {
                step: ticket.step,
                detail: String::from("action completion envelope missing schedule ticket"),
            }),
        }
    }

    pub(crate) fn scheduled_slots(
        &self,
        action: ActionId,
        step: StepIdx,
    ) -> Option<(SlotIdx, SlotIdx)> {
        self.scheduled_tickets
            .get(&(action, step))
            .map(|evidence| (evidence.input, evidence.output))
    }

    pub fn mark_completed(&mut self, action: ActionId, step: StepIdx) {
        resolution::record(
            &mut self.completed,
            &mut self.failed,
            (action, step),
            resolution::Outcome::Completed,
        );
    }
    pub(crate) fn mark_completed_envelope_effect(
        &mut self,
        ticket: ActionTicket,
        output: SlotIdx,
        encoded_len: u32,
        taint: Taint,
        value_digest: [u8; 32],
        action_abi_digest: WorkflowDigest,
    ) -> RecoveryResult<ActionReplayEffect> {
        let key = (ticket.action, ticket.step);
        let evidence = ActionCompletionEvidence {
            ticket,
            output,
            encoded_len,
            taint,
            value_digest,
            action_abi_digest,
        };
        let schedule =
            action_record_kernel::compare(self.scheduled_tickets.get(&key).map(|held| {
                held.ticket == ticket
                    && held.output == output
                    && held.action_abi_digest == action_abi_digest
            }));
        let completion = action_record_kernel::compare(
            self.completed_envelopes
                .get(&key)
                .map(|existing| *existing == evidence),
        );
        let resolved = self.is_resolved(ticket.action, ticket.step);
        let verdict = action_record_kernel::complete(schedule, completion, resolved);
        if verdict == Verdict::Apply {
            self.completed_envelopes.insert(key, evidence);
            self.completed.insert(key);
        }
        effect(verdict, ticket, "divergent action completion envelope")
    }

    pub fn mark_completed_envelope(
        &mut self,
        ticket: ActionTicket,
        output: SlotIdx,
        encoded_len: u32,
        taint: Taint,
        value_digest: [u8; 32],
        action_abi_digest: WorkflowDigest,
    ) -> RecoveryResult<()> {
        self.mark_completed_envelope_effect(
            ticket,
            output,
            encoded_len,
            taint,
            value_digest,
            action_abi_digest,
        )
        .map(|_| ())
    }

    pub(crate) fn require_failed_attempt_matches_schedule(
        &self,
        action: ActionId,
        step: StepIdx,
        attempt: u16,
    ) -> RecoveryResult<()> {
        let scheduled = self
            .scheduled_tickets
            .get(&(action, step))
            .map(|row| row.ticket.attempt);
        if !recovery_scheduled_match::failure(scheduled, attempt) {
            return Err(RecoveryError::ReplayDivergence {
                step,
                detail: String::from("action failure attempt does not match schedule ticket"),
            });
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn retry_grant(&self, action: ActionId, step: StepIdx) -> Option<u16> {
        self.retry_attempts.get(&(action, step)).copied()
    }

    pub fn mark_failed(&mut self, action: ActionId, step: StepIdx) {
        resolution::record(
            &mut self.completed,
            &mut self.failed,
            (action, step),
            resolution::Outcome::Failed,
        );
    }

    #[must_use]
    pub fn has_completed(&self, action: ActionId, step: StepIdx) -> bool {
        self.completed.contains(&(action, step))
    }

    #[must_use]
    pub fn has_failed(&self, action: ActionId, step: StepIdx) -> bool {
        self.failed.contains(&(action, step))
    }

    #[must_use]
    pub fn is_resolved(&self, action: ActionId, step: StepIdx) -> bool {
        resolution::resolved(&self.completed, &self.failed, &(action, step))
    }
}

/// Names a verdict the way that recovery reports it.
fn effect(
    verdict: Verdict,
    ticket: ActionTicket,
    divergence: &str,
) -> RecoveryResult<ActionReplayEffect> {
    let detail = match verdict {
        Verdict::Apply => return Ok(ActionReplayEffect::Apply),
        Verdict::Duplicate => return Ok(ActionReplayEffect::Duplicate),
        Verdict::Blocked => {
            return Err(RecoveryError::NonIdempotentActionBlocked {
                action: ticket.action,
                step: ticket.step,
            });
        }
        Verdict::WrongSchedule => "action completion envelope does not match schedule ticket",
        Verdict::Diverged => divergence,
    };
    Err(RecoveryError::ReplayDivergence {
        step: ticket.step,
        detail: String::from(detail),
    })
}

impl Default for ActionReplayTracker {
    fn default() -> Self {
        Self::new()
    }
}

#[path = "../retry_authority.rs"]
mod retry_authority;
