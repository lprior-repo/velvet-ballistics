use super::{JournalEvent, Process, RUN, RuntimeRecoveryProduct, TestResult};
use vb_runtime::{RuntimeError, runtime::RunImage};

// The first Dispatch is a durable pause before any Fail/Checkpoint pair,
// so all grants must replay in the tail.
fn first_dispatch(rows: &[JournalEvent]) -> TestResult<(&[JournalEvent], &[JournalEvent])> {
    let cut = rows
        .iter()
        .position(|row| matches!(row, JournalEvent::ActionScheduledTicket { .. }))
        .and_then(|index| index.checked_add(1))
        .ok_or("missing initial dispatch")?;
    rows.split_at_checked(cut)
        .ok_or_else(|| "missing retry tail".into())
}

// RecoveredIsLive: at X V after Retry the image path must give the same
// product that the caller checks against the model and the live process.
pub(super) fn compare(process: &Process, full: &RuntimeRecoveryProduct) -> TestResult {
    let rows = process.events()?;
    let (head, tail) = first_dispatch(&rows)?;
    let image = process
        .runtime
        .image_of_rows(RUN, head)?
        .ok_or("no dispatch pause")?;
    let digest = RunImage::rows_digest(head)?;
    let recover = |suffix: &[JournalEvent]| {
        process
            .runtime
            .recover_product_from_image(RUN, image.clone(), head, digest, suffix)
    };
    check_assert_eq!(&recover(tail)?, full);
    let mut stale = tail.to_vec();
    stale_start(&mut stale)?;
    check_assert_eq!(
        recover(&stale),
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("run_attempt_authority_mismatch"),
        })
    );
    Ok(())
}

// NoStaleAttempt: keep every journal key and the checkpoint intact, but
// let the next Dispatch claim the failed attempt instead of the granted one.
fn stale_start(rows: &mut [JournalEvent]) -> TestResult {
    let mut tail = rows.iter_mut();
    let grant = tail
        .find_map(|row| match row {
            JournalEvent::RetryCheckpoint { attempt, .. } => Some(*attempt),
            _ => None,
        })
        .ok_or("retry without a grant")?;
    let start = tail
        .find_map(|row| match row {
            JournalEvent::StepStarted { attempt, .. } => Some(attempt),
            _ => None,
        })
        .ok_or("grant without a start")?;
    check_assert_eq!(*start, grant);
    *start = grant.checked_sub(1).ok_or("invalid grant")?;
    Ok(())
}
