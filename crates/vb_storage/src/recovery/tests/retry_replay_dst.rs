#![forbid(unsafe_code)]

use super::{recovery_action_ticket, sample_digest};
use crate::recovery::types::ActionReplayEffect;
use crate::recovery::{ActionReplayTracker, RecoveryError, RecoveryResult};
use crate::retry_timer::RetryTimerV1;
use vb_core::{ActionId, ActionTicket, RunId, SeqNo, SlotIdx, StepIdx, Taint, WorkflowDigest};

#[derive(Clone, Copy)]
struct Schedule {
    ticket: ActionTicket,
    input: SlotIdx,
    output: SlotIdx,
    abi: WorkflowDigest,
}

impl Schedule {
    fn apply(self, tracker: &mut ActionReplayTracker) -> RecoveryResult<ActionReplayEffect> {
        tracker.mark_scheduled_ticket_effect(self.ticket, self.input, self.output, self.abi)
    }

    fn complete(self, tracker: &mut ActionReplayTracker) -> RecoveryResult<ActionReplayEffect> {
        tracker.require_scheduled_ticket(self.ticket, self.output, self.abi)?;
        tracker.mark_completed_envelope_effect(
            self.ticket,
            self.output,
            1,
            Taint::Clean,
            [7; 32],
            self.abi,
        )
    }

    // A mask is a replayable seed. Each bit changes one field of the authorized request.
    fn perturb(mut self, mask: u16) -> Self {
        if mask & 1 != 0 {
            self.ticket.attempt = 1;
        }
        if mask & 2 != 0 {
            self.ticket.capacity = 3;
        }
        if mask & 4 != 0 {
            self.ticket.seq = SeqNo::new(1);
        }
        if mask & 8 != 0 {
            self.ticket.run_attempt = 2;
        }
        if mask & 16 != 0 {
            self.ticket.idempotency_key ^= 1;
        }
        if mask & 32 != 0 {
            self.input = SlotIdx::new(2);
        }
        if mask & 64 != 0 {
            self.output = SlotIdx::new(3);
        }
        if mask & 128 != 0 {
            self.abi = sample_digest(9);
        }
        if mask & 256 != 0 {
            self.ticket.run = RunId::new(2);
        }
        self
    }
}

fn retry_timer(failed_ticket: ActionTicket) -> RetryTimerV1 {
    let checkpoint = vec![1];
    RetryTimerV1 {
        version: 1,
        failed_ticket,
        next_attempt: 2,
        generation: 1,
        scheduled_unix_ms: 10,
        deadline_unix_ms: 11,
        checkpoint_digest: *blake3::hash(&checkpoint).as_bytes(),
        checkpoint,
    }
}

#[test]
fn retry_replay_dst_preserves_authority_until_matching_schedule() {
    let first = Schedule {
        ticket: ActionTicket {
            capacity: 2,
            fencing_token: 1,
            ..recovery_action_ticket(RunId::new(1), StepIdx::ZERO, ActionId::new(1))
        },
        input: SlotIdx::new(0),
        output: SlotIdx::new(1),
        abi: sample_digest(8),
    };
    let mut failed = ActionReplayTracker::new();
    assert!(matches!(
        first.apply(&mut failed),
        Ok(ActionReplayEffect::Apply)
    ));
    failed.mark_failed(first.ticket.action, first.ticket.step);
    let timer = retry_timer(first.ticket);
    let next = Schedule {
        ticket: ActionTicket {
            attempt: timer.next_attempt,
            // A new dispatch can mint a fresh token for the retry.
            fencing_token: 2,
            ..first.ticket
        },
        ..first
    };
    assert!(matches!(
        next.apply(&mut failed),
        Err(RecoveryError::NonIdempotentActionBlocked { .. })
    ));
    assert!(failed.authorize_retry(&timer).is_ok());
    let duplicate = failed.authorize_retry(&timer);
    assert!(matches!(
        duplicate,
        Err(RecoveryError::ReplayDivergence { .. })
    ));
    for mask in 0..512 {
        let mut tracker = failed.clone();
        if mask != 0 {
            let outcome = next.perturb(mask).apply(&mut tracker);
            assert!(
                matches!(outcome, Err(RecoveryError::ReplayDivergence { .. })),
                "mask={mask} outcome={outcome:?}"
            );
            assert!(tracker.has_failed(first.ticket.action, first.ticket.step));
            assert!(
                tracker
                    .require_scheduled_ticket(first.ticket, first.output, first.abi)
                    .is_ok(),
                "mask={mask}"
            );
        }
        check_retry_suffix(tracker, first, next, mask);
    }
}

fn check_retry_suffix(
    mut tracker: ActionReplayTracker,
    first: Schedule,
    next: Schedule,
    mask: u16,
) {
    let ticket = next.ticket;
    let outcome = next.apply(&mut tracker);
    assert!(
        matches!(outcome, Ok(ActionReplayEffect::Apply)),
        "mask={mask} outcome={outcome:?}"
    );
    assert!(!tracker.is_resolved(ticket.action, ticket.step));
    assert!(matches!(
        next.apply(&mut tracker),
        Ok(ActionReplayEffect::Duplicate)
    ));
    assert!(matches!(
        first.complete(&mut tracker),
        Err(RecoveryError::ReplayDivergence { .. })
    ));
    assert!(matches!(
        next.complete(&mut tracker),
        Ok(ActionReplayEffect::Apply)
    ));
    assert!(matches!(
        next.complete(&mut tracker),
        Ok(ActionReplayEffect::Duplicate)
    ));
    assert!(matches!(
        first.apply(&mut tracker),
        Err(RecoveryError::NonIdempotentActionBlocked { .. })
    ));
    assert!(tracker.has_completed(ticket.action, ticket.step));
    assert!(!tracker.has_failed(ticket.action, ticket.step));
}
