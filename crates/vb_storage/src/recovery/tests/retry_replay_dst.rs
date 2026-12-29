#![forbid(unsafe_code)]

use super::{recovery_action_ticket, sample_digest};
use crate::recovery::types::ActionReplayEffect;
use crate::recovery::{ActionReplayTracker, RecoveryError, RecoveryResult};
use crate::retry_timer::RetryTimerV1;
use crate::test_assertions::TestResult;
use vb_core::{ActionId, ActionTicket, RunId, SeqNo, SlotIdx, StepIdx, Taint, WorkflowDigest};

const MODEL_ROWS: &str = include_str!("../../../tests/fixtures/retry_grant.txt");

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
fn resolution_reopens_only_the_authorized_owner_across_three_attempts() -> TestResult {
    let mut tracker = ActionReplayTracker::new();
    let action = ActionId::new(7);
    let step = StepIdx::new(9);
    let other_step = StepIdx::new(10);
    let other_action = ActionId::new(8);
    let schedule = |at| Schedule {
        ticket: ActionTicket {
            capacity: 3,
            fencing_token: 1,
            ..recovery_action_ticket(RunId::new(1), at, action)
        },
        input: SlotIdx::ZERO,
        output: SlotIdx::new(1),
        abi: sample_digest(8),
    };
    // Keep a neighboring failure with its own live grant and a completion
    // sharing only the step. Neither may move when this owner retries.
    let neighbor = schedule(other_step);
    check_assert_eq!(neighbor.apply(&mut tracker)?, ActionReplayEffect::Apply);
    tracker.mark_failed(action, other_step);
    tracker.authorize_retry(&retry_timer(neighbor.ticket))?;
    tracker.mark_completed(other_action, step);
    let first = schedule(step);
    let mut current = first;
    check_assert_eq!(first.apply(&mut tracker)?, ActionReplayEffect::Apply);
    for next_attempt in [2, 3] {
        tracker.mark_failed(action, step);
        check_condition!(tracker.is_resolved(action, step));
        check_condition!(tracker.has_failed(action, step));
        check_condition!(!tracker.has_completed(action, step));
        let mut timer = retry_timer(current.ticket);
        timer.next_attempt = next_attempt;
        timer.generation = u64::from(next_attempt);
        tracker.authorize_retry(&timer)?;
        check_condition!(tracker.is_resolved(action, step));
        check_condition!(matches!(
            first.apply(&mut tracker),
            Err(RecoveryError::ReplayDivergence { .. })
        ));
        check_assert_eq!(tracker.retry_grant(action, step), Some(next_attempt));
        check_condition!(tracker.is_resolved(action, step));
        current.ticket.attempt = next_attempt;
        current.ticket.fencing_token = u64::from(next_attempt);
        check_assert_eq!(current.apply(&mut tracker)?, ActionReplayEffect::Apply);
        check_assert_eq!(tracker.retry_grant(action, step), None);
        check_condition!(!tracker.is_resolved(action, step));
        check_condition!(tracker.is_resolved(action, other_step));
        check_condition!(tracker.has_failed(action, other_step));
        check_assert_eq!(tracker.retry_grant(action, other_step), Some(2));
        check_condition!(tracker.is_resolved(other_action, step));
        check_condition!(tracker.has_completed(other_action, step));
        check_condition!(!tracker.is_resolved(other_action, other_step));
    }
    tracker.mark_completed(action, step);
    check_condition!(tracker.is_resolved(action, step));
    check_condition!(tracker.has_completed(action, step));
    check_condition!(!tracker.has_failed(action, step));
    let mut second = neighbor;
    second.ticket.attempt = 2;
    second.ticket.fencing_token = 2;
    check_assert_eq!(second.apply(&mut tracker)?, ActionReplayEffect::Apply);
    check_condition!(!tracker.is_resolved(action, other_step));
    check_condition!(tracker.is_resolved(action, step));
    check_condition!(tracker.is_resolved(other_action, step));
    Ok(())
}

#[test]
fn retry_replay_dst_preserves_authority_until_matching_schedule() -> TestResult {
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
    let mut rows = Vec::new();
    let mut failed = ActionReplayTracker::new();
    check_condition!(matches!(
        first.apply(&mut failed),
        Ok(ActionReplayEffect::Apply)
    ));
    push_row(
        &mut rows,
        "-",
        "seed-schedule",
        "Apply",
        &failed,
        (first, first),
        "1",
    )?;

    failed.mark_failed(first.ticket.action, first.ticket.step);
    push_row(
        &mut rows,
        "-",
        "mark-failed",
        "FailureRecorded",
        &failed,
        (first, first),
        "-",
    )?;
    let timer = retry_timer(first.ticket);
    let next = Schedule {
        ticket: ActionTicket {
            attempt: timer.next_attempt,
            fencing_token: 2,
            ..first.ticket
        },
        ..first
    };

    let preauthorization = next.apply(&mut failed);
    check_condition!(matches!(
        preauthorization,
        Err(RecoveryError::NonIdempotentActionBlocked { .. })
    ));
    check_condition!(failed.has_failed(first.ticket.action, first.ticket.step));
    check_condition!(
        failed
            .require_scheduled_ticket(first.ticket, first.output, first.abi)
            .is_ok()
    );
    push_row(
        &mut rows,
        "-",
        "preauth-schedule",
        "NonIdempotentActionBlocked",
        &failed,
        (first, next),
        "2",
    )?;

    check_condition!(failed.authorize_retry(&timer).is_ok());
    push_row(
        &mut rows,
        "-",
        "grant",
        "Granted",
        &failed,
        (first, next),
        "-",
    )?;
    let duplicate_grant = failed.authorize_retry(&timer);
    check_condition!(matches!(
        duplicate_grant,
        Err(RecoveryError::ReplayDivergence { .. })
    ));
    push_row(
        &mut rows,
        "-",
        "duplicate-grant",
        "ReplayDivergence",
        &failed,
        (first, next),
        "-",
    )?;

    for mask in 0..512 {
        let mut tracker = failed.clone();
        if mask != 0 {
            let bad_schedule = next.perturb(mask).apply(&mut tracker);
            check_condition!(
                matches!(bad_schedule, Err(RecoveryError::ReplayDivergence { .. })),
                "mask={mask} outcome={bad_schedule:?}"
            );
            check_condition!(tracker.has_failed(first.ticket.action, first.ticket.step));
            check_condition!(
                tracker
                    .require_scheduled_ticket(first.ticket, first.output, first.abi)
                    .is_ok(),
                "mask={mask} changed the retained schedule"
            );
            push_row(
                &mut rows,
                &mask.to_string(),
                "bad-schedule",
                "ReplayDivergence",
                &tracker,
                (first, next),
                "2",
            )?;
        }
        check_retry_suffix(&mut rows, tracker, first, next, mask)?;
    }

    rows.sort_unstable();
    check_assert_eq!(rows.len(), MODEL_ROWS.lines().count());
    for (actual, expected) in rows.iter().zip(MODEL_ROWS.lines()) {
        check_assert_eq!(actual, expected, "Rust tracker replay diverged from TLC");
    }
    Ok(())
}

fn check_retry_suffix(
    rows: &mut Vec<String>,
    mut tracker: ActionReplayTracker,
    first: Schedule,
    next: Schedule,
    mask: u16,
) -> TestResult {
    let mask = mask.to_string();
    let ticket = next.ticket;
    let outcome = next.apply(&mut tracker);
    check_condition!(
        matches!(outcome, Ok(ActionReplayEffect::Apply)),
        "mask={mask} outcome={outcome:?}"
    );
    check_condition!(!tracker.is_resolved(ticket.action, ticket.step));
    push_row(
        rows,
        &mask,
        "matching-retry",
        "Apply",
        &tracker,
        (first, next),
        "2",
    )?;

    check_condition!(matches!(
        next.apply(&mut tracker),
        Ok(ActionReplayEffect::Duplicate)
    ));
    push_row(
        rows,
        &mask,
        "duplicate-schedule",
        "Duplicate",
        &tracker,
        (first, next),
        "2",
    )?;

    let stale_completion = first.complete(&mut tracker);
    check_condition!(matches!(
        stale_completion,
        Err(RecoveryError::ReplayDivergence { .. })
    ));
    check_condition!(!tracker.is_resolved(ticket.action, ticket.step));
    push_row(
        rows,
        &mask,
        "stale-completion",
        "ReplayDivergence",
        &tracker,
        (first, next),
        "1",
    )?;

    let wrong_abi = tracker.mark_completed_envelope(
        ticket,
        next.output,
        1,
        Taint::Clean,
        [7; 32],
        sample_digest(9),
    );
    check_condition!(matches!(
        wrong_abi,
        Err(RecoveryError::ReplayDivergence { .. })
    ));
    push_row(
        rows,
        &mask,
        "wrong-abi",
        "ReplayDivergence",
        &tracker,
        (first, next),
        "2",
    )?;

    check_condition!(matches!(
        next.complete(&mut tracker),
        Ok(ActionReplayEffect::Apply)
    ));
    check_condition!(tracker.has_completed(ticket.action, ticket.step));
    check_condition!(!tracker.has_failed(ticket.action, ticket.step));
    push_row(
        rows,
        &mask,
        "completion",
        "Apply",
        &tracker,
        (first, next),
        "2",
    )?;

    check_condition!(matches!(
        next.complete(&mut tracker),
        Ok(ActionReplayEffect::Duplicate)
    ));
    push_row(
        rows,
        &mask,
        "duplicate-completion",
        "Duplicate",
        &tracker,
        (first, next),
        "2",
    )?;

    check_condition!(matches!(
        first.apply(&mut tracker),
        Err(RecoveryError::NonIdempotentActionBlocked { .. })
    ));
    check_condition!(tracker.has_completed(ticket.action, ticket.step));
    check_condition!(!tracker.has_failed(ticket.action, ticket.step));
    push_row(
        rows,
        &mask,
        "old-schedule",
        "NonIdempotentActionBlocked",
        &tracker,
        (first, next),
        "1",
    )?;
    Ok(())
}

fn push_row(
    rows: &mut Vec<String>,
    mask: &str,
    operation: &str,
    result: &str,
    tracker: &ActionReplayTracker,
    (old, retry): (Schedule, Schedule),
    fence: &str,
) -> TestResult {
    let action = old.ticket.action;
    let step = old.ticket.step;
    let scheduled = if tracker
        .require_scheduled_ticket(old.ticket, old.output, old.abi)
        .is_ok()
    {
        "old"
    } else if tracker
        .require_scheduled_ticket(retry.ticket, retry.output, retry.abi)
        .is_ok()
    {
        "retry"
    } else {
        "none"
    };
    let failed = if tracker.has_failed(action, step) {
        "failed"
    } else {
        "open"
    };
    let grant = match tracker.retry_grant(action, step) {
        Some(2) => "2",
        Some(attempt) => return Err(format!("unexpected grant for attempt {attempt}").into()),
        None => "none",
    };
    let completed = if tracker.has_completed(action, step) {
        "complete"
    } else {
        "open"
    };
    let ordinal = rows
        .iter()
        .rev()
        .take_while(|row| row.split_once('|').is_some_and(|(key, _)| key == mask))
        .count()
        .checked_add(usize::from(mask == "0"))
        .ok_or("retry row ordinal overflow")?;
    rows.push(format!(
        "{mask}|{ordinal}|{operation}|{result}|{scheduled}|{failed}|{grant}|{completed}|{fence}"
    ));
    Ok(())
}
