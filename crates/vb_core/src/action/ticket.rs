use crate::ids::{ActionId, RunId, SeqNo, StepIdx};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ActionTicket {
    pub run: RunId,
    pub step: StepIdx,
    pub seq: SeqNo,
    pub action: ActionId,
    pub run_attempt: u16,
    pub attempt: u16,
    pub idempotency_key: u128,
    pub capacity: u16,
    pub fencing_token: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewActionTicket {
    pub run: RunId,
    pub step: StepIdx,
    pub seq: SeqNo,
    pub action: ActionId,
    pub run_attempt: u16,
    pub attempt: u16,
    pub idempotency_key: u128,
    pub capacity: u16,
    pub fencing_token: u64,
}

impl ActionTicket {
    #[must_use]
    pub fn same_invocation(&self, other: &Self) -> bool {
        self.run == other.run
            && self.step == other.step
            && self.seq == other.seq
            && self.action == other.action
            && self.run_attempt == other.run_attempt
            && self.attempt == other.attempt
            && self.idempotency_key == other.idempotency_key
            && self.capacity == other.capacity
    }
}

#[must_use]
pub fn compute_action_idempotency_key(
    run: RunId,
    run_attempt: u16,
    seq: SeqNo,
    action: ActionId,
) -> u128 {
    let run_part = u128::from(run.get());
    let attempt_part = u128::from(run_attempt);
    let seq_part = u128::from(seq.get());
    let action_part = u128::from(action.get());
    run_part
        .wrapping_mul(0x6c62272e07bb0143_u128)
        .wrapping_add(attempt_part)
        .wrapping_mul(0x3b4f1a5b6c2d8e7f_u128)
        .wrapping_add(seq_part)
        .wrapping_mul(0x5bd1e9956c7b4d3a_u128)
        .wrapping_add(action_part)
}

#[must_use]
pub fn action_ticket_has_valid_key(ticket: ActionTicket) -> bool {
    ticket.idempotency_key
        == compute_action_idempotency_key(ticket.run, ticket.run_attempt, ticket.seq, ticket.action)
}

pub fn issue_action_ticket(spec: NewActionTicket) -> ActionTicket {
    ActionTicket {
        run: spec.run,
        step: spec.step,
        seq: spec.seq,
        action: spec.action,
        run_attempt: spec.run_attempt,
        attempt: spec.attempt,
        idempotency_key: spec.idempotency_key,
        capacity: spec.capacity,
        fencing_token: spec.fencing_token,
    }
}
