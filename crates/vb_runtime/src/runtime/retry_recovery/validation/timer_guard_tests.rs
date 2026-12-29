use super::*;
use vb_core::ids::{ActionId, SeqNo};
use vb_storage::EventSeq;

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn ticket() -> ActionTicket {
    let run = RunId::new(41);
    let step = StepIdx::ZERO;
    let seq = SeqNo::new(1);
    let action = ActionId::new(0);
    ActionTicket {
        run,
        step,
        seq,
        action,
        run_attempt: 1,
        attempt: 1,
        idempotency_key: vb_core::action::compute_step_action_key(run, 1, step, seq, action),
        capacity: 3,
        fencing_token: 1,
    }
}

fn timer_for(image: &RunCheckpointV1) -> Check<RetryTimerV1> {
    let checkpoint = postcard::to_allocvec(image)?;
    let timer = RetryTimerV1 {
        version: 1,
        failed_ticket: ticket(),
        next_attempt: 2,
        generation: 9,
        scheduled_unix_ms: 100,
        deadline_unix_ms: 125,
        checkpoint_digest: blake3::hash(&checkpoint).into(),
        checkpoint,
    };
    timer.validate()?;
    Ok(timer)
}

fn mismatch(result: RuntimeResult<()>) -> Check {
    match result {
        Err(RuntimeError::Recovery { error })
            if error == "retry timer: checkpoint/failure/policy identity mismatch" =>
        {
            Ok(())
        }
        _ => Err("expected timer identity mismatch".into()),
    }
}

#[test]
fn timer_checkpoint_requires_successor_and_indexed_attempt() -> Check {
    let (_, mut image) = crate::run_checkpoint_tests::timer_image()?;
    let timer = timer_for(&image)?;
    let check = |image: &RunCheckpointV1, seq| {
        validate_checkpoint_ticket_fields(
            image,
            ticket().run,
            (seq, StepIdx::ZERO, 1),
            ticket(),
            &timer,
        )
    };
    check(&image, EventSeq::new(9))?;
    mismatch(check(&image, EventSeq::new(10)))?;
    image.prior_seq = u64::MAX;
    mismatch(check(&image, EventSeq::ZERO))?;
    image.prior_seq = 8;
    image.action_attempts = Box::from([]);
    mismatch(check(&image, EventSeq::new(9)))?;
    image.action_attempts = Box::from([1]);
    mismatch(check(&image, EventSeq::new(9)))
}

#[test]
fn timer_schedule_requires_exact_policy_delay_generation_and_capacity() -> Check {
    let (workflow, image) = crate::run_checkpoint_tests::timer_image()?;
    let mut timer = timer_for(&image)?;
    let check = |timer: &RetryTimerV1| {
        validate_checkpoint_schedule(
            &image,
            ticket().run,
            (EventSeq::new(9), StepIdx::ZERO, 1),
            timer,
            &workflow,
        )
    };
    check(&timer)?;
    for deadline in [99, 124, 126] {
        timer.deadline_unix_ms = deadline;
        mismatch(check(&timer))?;
    }
    timer.deadline_unix_ms = 125;
    timer.generation = 8;
    mismatch(check(&timer))?;
    timer.generation = 9;
    timer.failed_ticket.capacity = 4;
    mismatch(check(&timer))
}

#[test]
fn failure_must_be_adjacent_and_exact() -> Check {
    let row = FailureRow {
        run: ticket().run,
        step: StepIdx::ZERO,
        action: ActionId::new(0),
        attempt: 1,
    };
    validate_failure_adjacency(Some(row), ticket())?;
    for other in [
        None,
        Some(FailureRow {
            run: RunId::new(42),
            ..row
        }),
        Some(FailureRow {
            step: StepIdx::new(1),
            ..row
        }),
        Some(FailureRow {
            action: ActionId::new(1),
            ..row
        }),
        Some(FailureRow { attempt: 2, ..row }),
    ] {
        if !matches!(validate_failure_adjacency(other, ticket()),
            Err(RuntimeError::Recovery {error}) if error == "retry timer: timer is not adjacent to the exact action failure")
        {
            return Err("unexpected failure adjacency result".into());
        }
    }
    Ok(())
}
