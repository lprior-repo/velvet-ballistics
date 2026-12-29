use super::{
    ActionTicket, CompiledWorkflow, PendingTimerKind, RunId, RuntimeError, Shard, SlotIdx,
    SlotValue, StepIdx, retryable_failure, small_config, submit_run, suspended_workflow,
};
use crate::recovery::{RecoveredRetryTimer, RecoveredRunBoundary as Boundary};
use crate::run_checkpoint::RunCheckpointV1;
use crate::shard::helpers::timer::with_test_time;
use crate::test_assertions::TestResult;
use std::time::{Duration, Instant};

const RUN: RunId = RunId::new(8201);
const PEER: RunId = RunId::new(8202);

// Each row starts cold. The checkpoint can be refused before reservation, or
// the clock can fail after reservation. Only admission publishes the ticket.
#[derive(Clone, Copy)]
enum Cut {
    NoImage,
    WrongStep,
    ZeroGeneration,
    NoClock,
    Prepared,
    Admitted,
}

#[test]
fn recovered_timer_ownership_replays_delayed_fences() -> TestResult {
    let (image, ticket) = checkpoint()?;
    for cut in [
        Cut::NoImage,
        Cut::WrongStep,
        Cut::ZeroGeneration,
        Cut::NoClock,
        Cut::Prepared,
    ] {
        replay(&image, ticket, cut, 7)?;
    }
    for fence in [1, 1 << 32, 1 << 63, u64::MAX - 1, u64::MAX] {
        for peer in [7, u64::MAX - 1] {
            replay(
                &image,
                ActionTicket {
                    fencing_token: fence,
                    ..ticket
                },
                Cut::Admitted,
                peer,
            )?;
        }
    }
    Ok(())
}

fn checkpoint() -> TestResult<(RunCheckpointV1, ActionTicket)> {
    let mut parts = suspended_workflow().ok_or("workflow")?.to_parts();
    parts.nodes.first_mut().ok_or("action")?.retry = Some(vb_core::workflow::CompiledRetryPolicy {
        max_attempts: 2,
        delay_ms: 50,
    });
    let workflow = CompiledWorkflow::try_from_parts(parts)?;
    let mut shard = Shard::new(small_config())?;
    submit_run(
        &mut shard,
        RUN,
        workflow,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let failure = retryable_failure();
    let issued = shard
        .pending_action_get(RUN)
        .ok_or("missing issued action")?;
    let ticket = shard.ticket_with_retry_capacity(issued, failure.retry_policy)?;
    let state = shard.run_state_get(RUN).ok_or("missing run")?;
    let plan = super::super::preflight_action_failure(state, ticket, &failure)?;
    let image = shard.retry_timer_checkpoint(RUN, &plan, state)?;
    check_assert_eq!(image.action_attempts.first(), Some(&2));
    Ok((image, ticket))
}

fn replay(image: &RunCheckpointV1, failed: ActionTicket, cut: Cut, peer: u64) -> TestResult {
    let mut shard = Shard::new(small_config())?;
    shard.fencing_tokens.restore(PEER, peer);
    let boundary = timer_boundary(failed, cut);
    let now = Instant::now();
    let wall = (!matches!(cut, Cut::NoClock)).then_some(1000);
    let checkpoint = (!matches!(cut, Cut::NoImage)).then_some(image);
    let result = with_test_time(now, wall, || {
        shard.recovered_retry_timer(boundary, checkpoint)
    });
    check_preparation(&shard, result, now, cut)?;
    if matches!(cut, Cut::Admitted) {
        shard.publish_failed_ticket(boundary)?;
        check_published(&mut shard, failed, peer)?;
    }
    check_condition!(shard.fencing_tokens.accepts(PEER, peer));
    Ok(())
}

fn timer_boundary(failed: ActionTicket, cut: Cut) -> Boundary {
    Boundary::from_retry_timer(RecoveredRetryTimer {
        step: if matches!(cut, Cut::WrongStep) {
            StepIdx::new(1)
        } else {
            failed.step
        },
        generation: if matches!(cut, Cut::ZeroGeneration) {
            0
        } else {
            19
        },
        deadline_unix_ms: 1020,
        delay_ms: 50,
        failed_ticket: failed,
    })
}

fn check_preparation(
    shard: &Shard,
    result: crate::RuntimeResult<Option<crate::shard::types::PendingTimer>>,
    now: Instant,
    cut: Cut,
) -> TestResult {
    let (capacity, saved) = shard.fencing_tokens.failed_slot_snapshot(RUN);
    check_assert_eq!(
        capacity > 0,
        matches!(cut, Cut::NoClock | Cut::Prepared | Cut::Admitted)
    );
    check_assert_eq!(saved, None);
    check_condition!(shard.timer_entry(RUN).is_none());
    check_condition!(shard.fencing_tokens.accepts(RUN, 23));
    if matches!(cut, Cut::Prepared | Cut::Admitted) {
        let timer = result?.ok_or("missing prepared timer")?;
        check_assert_eq!(timer.step, StepIdx::ZERO);
        check_assert_eq!(timer.generation, 19);
        check_assert_eq!(timer.kind, PendingTimerKind::Wait);
        check_assert_eq!(
            timer.deadline.checked_duration_since(now),
            Some(Duration::from_millis(21))
        );
    } else {
        check_assert_eq!(result, Err(RuntimeError::InvalidTimerFire));
    }
    Ok(())
}

fn check_published(shard: &mut Shard, failed: ActionTicket, peer: u64) -> TestResult {
    let (_, saved) = shard.fencing_tokens.failed_slot_snapshot(RUN);
    check_assert_eq!(saved, Some(failed));
    check_condition!(shard.fencing_tokens.accepts(RUN, failed.fencing_token));
    let retry = ActionTicket {
        attempt: 2,
        fencing_token: 0,
        idempotency_key: !failed.idempotency_key,
        ..failed
    };
    let candidate = shard.prepare_fenced_action_ticket(RUN, retry);
    match failed.fencing_token.max(peer).checked_add(1) {
        Some(next) => {
            let ticket = candidate?;
            check_assert_eq!(ticket.fencing_token, next);
            check_assert_eq!(ticket.idempotency_key, failed.idempotency_key);
            check_condition!(!shard.fencing_tokens.accepts(RUN, next));
        }
        None => check_assert_eq!(
            candidate,
            Err(RuntimeError::UnsupportedOperation {
                operation: "action_fencing_exhausted",
            })
        ),
    }
    Ok(())
}
