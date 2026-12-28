use crate::ids::{ActionId, RunId, SeqNo, StepIdx};
use serde::{Deserialize, Serialize};

#[path = "key_round.rs"]
mod key_round;
use key_round::STEP_MULTIPLIER;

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
        super::ticket_match::same(self.invocation(), other.invocation())
    }

    fn invocation(&self) -> super::ticket_match::Invocation {
        (
            self.run.get(),
            self.step.get(),
            self.seq.get(),
            self.action.get(),
            self.run_attempt,
            self.attempt,
            self.idempotency_key,
            self.capacity,
        )
    }
}

/// The key of tickets issued before the step was part of it. Journals still hold such
/// tickets, and a retry of one keeps its key, so the form stays valid.
#[must_use]
pub fn compute_action_idempotency_key(
    run: RunId,
    run_attempt: u16,
    seq: SeqNo,
    action: ActionId,
) -> u128 {
    let key = key_round::absorb(
        u128::from(run.get()),
        0x6c62_272e_07bb_0143,
        u128::from(run_attempt),
    );
    let key = key_round::absorb(key, 0x3b4f_1a5b_6c2d_8e7f, u128::from(seq.get()));
    key_round::absorb(key, 0x5bd1_e995_6c7b_4d3a, u128::from(action.get()))
}

/// The key of a new ticket. An error handler runs under the sequence number of the call
/// that failed, so without the step the two calls would look like one to a provider.
#[must_use]
pub fn compute_step_action_key(
    run: RunId,
    run_attempt: u16,
    step: StepIdx,
    seq: SeqNo,
    action: ActionId,
) -> u128 {
    key_round::absorb(
        compute_action_idempotency_key(run, run_attempt, seq, action),
        STEP_MULTIPLIER,
        u128::from(step.get()),
    )
}

#[must_use]
pub fn action_ticket_has_valid_key(ticket: ActionTicket) -> bool {
    let ActionTicket {
        run,
        step,
        seq,
        action,
        run_attempt,
        idempotency_key: key,
        ..
    } = ticket;
    super::ticket_match::valid_key(
        key,
        compute_step_action_key(run, run_attempt, step, seq, action),
        compute_action_idempotency_key(run, run_attempt, seq, action),
    )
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
