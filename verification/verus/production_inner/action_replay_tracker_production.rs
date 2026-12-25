// Source: crates/vb_storage/src/recovery/types/replay.rs:17-231
// Source: crates/vb_storage/src/recovery/retry_authority.rs:5-69
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

pub use vb_core::{ActionId, ActionTicket, SlotIdx, StepIdx, Taint, WorkflowDigest};
#[path = "../../../crates/vb_storage/src/recovery/retry_identity_kernel.rs"]
mod retry_identity_kernel;

#[derive(Debug, PartialEq, Eq)]
pub enum RecoveryError {
    NonIdempotentActionBlocked { action: ActionId, step: StepIdx },
    ReplayDivergence { step: StepIdx, detail: String },
}

pub type RecoveryResult<T> = Result<T, RecoveryError>;

// VERBATIM PRODUCTION: ActionReplayTracker block
// Source: crates/vb_storage/src/recovery/types/replay.rs:17-231

// `crates/vb_storage/src/recovery/types/replay.rs:17-23` has PRIVATE fields
#[derive(Debug, Clone)]
pub struct ActionReplayTracker {
    pub retry_attempts: std::collections::HashMap<(ActionId, StepIdx), u16>,
    pub scheduled_tickets: std::collections::HashMap<(ActionId, StepIdx), ActionScheduleEvidence>,
    pub completed: std::collections::HashSet<(ActionId, StepIdx)>,
    pub failed: std::collections::HashSet<(ActionId, StepIdx)>,
    pub completed_envelopes:
        std::collections::HashMap<(ActionId, StepIdx), ActionCompletionEvidence>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionScheduleEvidence {
    pub ticket: ActionTicket,
    pub input: SlotIdx,
    pub output: SlotIdx,
    pub action_abi_digest: WorkflowDigest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionCompletionEvidence {
    pub ticket: ActionTicket,
    pub output: SlotIdx,
    pub encoded_len: u32,
    pub taint: Taint,
    pub value_digest: [u8; 32],
    pub action_abi_digest: WorkflowDigest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActionReplayEffect {
    Apply,
    Duplicate,
}

fn identity(
    ticket: &ActionTicket,
    input: SlotIdx,
    output: SlotIdx,
) -> retry_identity_kernel::Identity {
    retry_identity_kernel::Identity {
        run: ticket.run.get(),
        incarnation: ticket.run_attempt,
        capacity: ticket.capacity,
        sequence: ticket.seq.get(),
        key: ticket.idempotency_key,
        input: input.get(),
        output: output.get(),
    }
}

impl ActionReplayTracker {
    pub(crate) fn observe_new_invocation(
        &mut self,
        prefix: &[crate::JournalEvent],
        event: &crate::JournalEvent,
        plan: Option<&vb_core::CompiledWorkflow>,
    ) {
        let (Some(plan), crate::JournalEvent::ActionScheduledTicket { ticket, .. }) = (plan, event)
        else {
            return;
        };
        let key = (ticket.action, ticket.step);
        let Some(old) = self.scheduled_tickets.get(&key) else {
            return;
        };
        if self.is_settled(key, old.ticket)
            && continues_schedule(old, prefix.last(), event)
            && dispatches(plan, *ticket, old)
            && crossed_loop(prefix, plan, old.ticket)
        {
            self.completed.remove(&key);
            self.failed.remove(&key);
            self.completed_envelopes.remove(&key);
            self.scheduled_tickets.remove(&key);
        }
    }

    /// The last invocation of this step is over: it completed, or it failed with
    /// no retry outstanding.
    fn is_settled(&self, key: (ActionId, StepIdx), old: ActionTicket) -> bool {
        if self.failed.contains(&key) {
            !self.completed.contains(&key) && !self.retry_attempts.contains_key(&key)
        } else {
            self.completed_envelopes
                .get(&key)
                .is_some_and(|end| end.ticket == old)
        }
    }

    #[must_use]
    pub fn new() -> Self {
        Self {
            retry_attempts: std::collections::HashMap::new(),
            scheduled_tickets: std::collections::HashMap::new(),
            completed: std::collections::HashSet::new(),
            failed: std::collections::HashSet::new(),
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
        self.consume_retry(ticket, input, output, action_abi_digest)?;
        let key = (ticket.action, ticket.step);
        if self.is_resolved(ticket.action, ticket.step) {
            return Err(RecoveryError::NonIdempotentActionBlocked {
                action: ticket.action,
                step: ticket.step,
            });
        }
        let evidence = ActionScheduleEvidence {
            ticket,
            input,
            output,
            action_abi_digest,
        };
        match self.scheduled_tickets.get(&key).copied() {
            Some(existing) if existing == evidence => Ok(ActionReplayEffect::Duplicate),
            Some(_) => Err(RecoveryError::ReplayDivergence {
                step: ticket.step,
                detail: String::from("divergent action schedule ticket"),
            }),
            None => {
                self.scheduled_tickets.insert(key, evidence);
                Ok(ActionReplayEffect::Apply)
            }
        }
    }

    pub(crate) fn require_scheduled_ticket(
        &self,
        ticket: ActionTicket,
        output: SlotIdx,
        action_abi_digest: WorkflowDigest,
    ) -> RecoveryResult<()> {
        let key = (ticket.action, ticket.step);
        match self.scheduled_tickets.get(&key).copied() {
            Some(existing)
                if existing.ticket == ticket
                    && existing.output == output
                    && existing.action_abi_digest == action_abi_digest =>
            {
                Ok(())
            }
            Some(_) => Err(RecoveryError::ReplayDivergence {
                step: ticket.step,
                detail: String::from("action completion envelope does not match schedule ticket"),
            }),
            None => Err(RecoveryError::ReplayDivergence {
                step: ticket.step,
                detail: String::from("action completion envelope missing schedule ticket"),
            }),
        }
    }

    pub fn mark_completed(&mut self, action: ActionId, step: StepIdx) {
        self.completed.insert((action, step));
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
        if let Some(schedule) = self.scheduled_tickets.get(&key).copied()
            && (schedule.ticket != ticket || schedule.output != output)
        {
            return Err(RecoveryError::ReplayDivergence {
                step: ticket.step,
                detail: String::from("action completion envelope does not match schedule ticket"),
            });
        }
        match self.completed_envelopes.get(&key).copied() {
            Some(existing) if existing == evidence => Ok(ActionReplayEffect::Duplicate),
            Some(_) => Err(RecoveryError::ReplayDivergence {
                step: ticket.step,
                detail: String::from("divergent action completion envelope"),
            }),
            None if self.completed.contains(&key) || self.failed.contains(&key) => {
                Err(RecoveryError::NonIdempotentActionBlocked {
                    action: ticket.action,
                    step: ticket.step,
                })
            }
            None => {
                self.completed_envelopes.insert(key, evidence);
                self.completed.insert(key);
                Ok(ActionReplayEffect::Apply)
            }
        }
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
        if let Some(schedule) = self.scheduled_tickets.get(&(action, step))
            && schedule.ticket.attempt != attempt
        {
            return Err(RecoveryError::ReplayDivergence {
                step,
                detail: String::from("action failure attempt does not match schedule ticket"),
            });
        }
        Ok(())
    }

    pub fn mark_failed(&mut self, action: ActionId, step: StepIdx) {
        self.failed.insert((action, step));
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
        self.completed.contains(&(action, step)) || self.failed.contains(&(action, step))
    }
}

impl Default for ActionReplayTracker {
    fn default() -> Self {
        Self::new()
    }
}

/// The next pass of a loop schedules the same step again with a later sequence
/// number, starting from the attempt the step had already reached.
fn continues_schedule(
    old: &ActionScheduleEvidence,
    previous: Option<&crate::JournalEvent>,
    event: &crate::JournalEvent,
) -> bool {
    let (
        Some(crate::JournalEvent::StepStarted {
            run,
            step,
            attempt,
            seq: start,
        }),
        crate::JournalEvent::ActionScheduledTicket {
            run: scheduled_run,
            seq,
            ticket,
            input,
            output,
            action_abi_digest,
        },
    ) = (previous, event)
    else {
        return false;
    };
    *scheduled_run == *run
        && ticket.run == *run
        && ticket.step == *step
        && start.get().checked_add(1) == Some(seq.get())
        && ticket.run_attempt == *attempt
        && ticket.run_attempt == old.ticket.run_attempt
        && ticket.run == old.ticket.run
        && ticket.attempt == old.ticket.attempt.max(1)
        && ticket.capacity == old.ticket.capacity
        && ticket.seq > old.ticket.seq
        && old.input == *input
        && old.output == *output
        && old.action_abi_digest == *action_abi_digest
}

fn dispatches(
    plan: &vb_core::CompiledWorkflow,
    ticket: ActionTicket,
    old: &ActionScheduleEvidence,
) -> bool {
    vb_core::action::action_ticket_has_valid_key(ticket)
        && plan.node(ticket.step).is_some_and(|node| {
            node.output.slot() == Some(old.output)
                && matches!(node.kind, vb_core::CompiledNodeKind::Do { action, input }
                    if action == ticket.action && input == old.input)
        })
}

/// Whether a loop around the step went back to its body since the step's last
/// invocation ended.
fn crossed_loop(
    history: &[crate::JournalEvent],
    plan: &vb_core::CompiledWorkflow,
    previous: ActionTicket,
) -> bool {
    use crate::JournalEvent as E;
    let mut crossed = false;
    let mut next_start = None;
    for event in history.iter().rev() {
        match event {
            E::ActionCompletedEnvelope { ticket, .. } if ticket.step == previous.step => {
                return crossed && *ticket == previous;
            }
            E::ActionFailedEvent { step, attempt, .. } if *step == previous.step => {
                return crossed && *attempt == previous.attempt;
            }
            E::StepStarted { step, attempt, .. } => next_start = Some((*step, *attempt)),
            E::StepSucceeded { step, .. } => {
                if let Some(region) = plan.loop_region(*step) {
                    crossed |= next_start == Some((region.body(), previous.run_attempt))
                        && region.body() <= previous.step
                        && previous.step < region.control();
                }
            }
            _ => {}
        }
    }
    false
}

impl ActionReplayTracker {
    pub(crate) fn authorize_retry(
        &mut self,
        timer: &vb_storage::retry_timer::RetryTimerV1,
    ) -> RecoveryResult<()> {
        timer.validate().map_err(|_| invalid(timer.failed_ticket))?;
        let ticket = timer.failed_ticket;
        let key = (ticket.action, ticket.step);
        if !self.failed.contains(&key)
            || self.completed.contains(&key)
            || self
                .scheduled_tickets
                .get(&key)
                .is_none_or(|old| old.ticket != ticket)
            || self
                .retry_attempts
                .insert(key, timer.next_attempt)
                .is_some()
        {
            return Err(invalid(ticket));
        }
        Ok(())
    }

    pub(crate) fn consume_retry(
        &mut self,
        ticket: ActionTicket,
        input: SlotIdx,
        output: SlotIdx,
        abi: WorkflowDigest,
    ) -> RecoveryResult<()> {
        let key = (ticket.action, ticket.step);
        let Some(next) = self.retry_attempts.get(&key).copied() else {
            return Ok(());
        };
        let old = self
            .scheduled_tickets
            .get(&key)
            .ok_or_else(|| invalid(ticket))?;
        let previous = old.ticket;
        if !self.failed.contains(&key)
            || self.completed.contains(&key)
            || ticket.attempt != next
            || ticket.run != previous.run
            || ticket.run_attempt != previous.run_attempt
            || ticket.capacity != previous.capacity
            || ticket.idempotency_key != previous.idempotency_key
            || ticket.seq != previous.seq
            || old.input != input
            || old.output != output
            || old.action_abi_digest != abi
            || !vb_core::action::action_ticket_has_valid_key(ticket)
        {
            return Err(invalid(ticket));
        }
        self.retry_attempts.remove(&key);
        self.failed.remove(&key);
        self.scheduled_tickets.remove(&key);
        Ok(())
    }
}

fn invalid(ticket: ActionTicket) -> RecoveryError {
    RecoveryError::ReplayDivergence {
        step: ticket.step,
        detail: "invalid durable retry authority".into(),
    }
}
