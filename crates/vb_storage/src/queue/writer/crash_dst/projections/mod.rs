//! Project the acknowledged TLC prefixes onto two payloads. These are clean
//! reopens. Admission and checkpoint maintenance bracket the modeled writes.
use super::{
    ACKED, EventSeq, FjallJournal, JournalEvent as E, JournalWriterQueue, StorageLimits, cuts,
    model_prefix,
};
use crate::{SideEffectCertainty as Certainty, test_assertions::TestResult};
use vb_core::{ActionId, ActionTicket, RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
mod admitted;

const RUN: RunId = RunId::new(73);

pub(super) fn reopen() -> TestResult {
    project(tickets(), |_| Ok(()), incident)?;
    admitted::check()
}

fn project(
    rows: [E; 4],
    setup: impl FnOnce(&FjallJournal) -> TestResult,
    observe: impl Fn(&FjallJournal, &[E], usize) -> TestResult,
) -> TestResult<tempfile::TempDir> {
    let dir = tempfile::tempdir()?;
    let db = FjallJournal::open(dir.path(), None)?;
    setup(&db)?;
    let base = db.events_for_run_full(RUN)?;
    drop(db);
    let queue = enqueue(rows.clone())?;
    for cut in cuts().filter(|cut| cut.phase == ACKED) {
        let prefix = model_prefix(cut, None)?;
        check_assert_eq!(prefix, cut.prefix);
        queue.flush_batch_durable(&FjallJournal::open(dir.path(), None)?)?;
        let db = FjallJournal::open(dir.path(), None)?;
        let actual = db.events_for_run_full(RUN)?;
        let expected = base.iter().chain(rows.iter().take(prefix));
        check_condition!(actual.iter().eq(expected));
        observe(&db, &actual, prefix)?;
    }
    Ok(dir)
}

fn enqueue([first, a, b, last]: [E; 4]) -> TestResult<JournalWriterQueue> {
    let queue = JournalWriterQueue::new(4, 1, StorageLimits::DEFAULT)?;
    queue.enqueue_journaled(first)?;
    queue.enqueue_journaled_batch(vec![a, b])?;
    queue.enqueue_journaled(last)?;
    Ok(queue)
}

fn scheduled(seq: u64, step: u16) -> E {
    let ticket = ActionTicket {
        run: RUN,
        step: StepIdx::new(step),
        seq: SeqNo::new(seq),
        action: ActionId::new(2),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 0,
    };
    E::ActionScheduledTicket {
        run: RUN,
        seq: EventSeq::new(seq),
        ticket,
        input: SlotIdx::ZERO,
        output: SlotIdx::new(1),
        action_abi_digest: WorkflowDigest::from_bytes([7; 32]),
    }
}

fn tickets() -> [E; 4] {
    [
        scheduled(0, 1),
        super::event(1),
        scheduled(2, 2),
        E::RunKilled {
            run: RUN,
            seq: EventSeq::new(3),
            attempt: 1,
        },
    ]
}

fn incident(db: &FjallJournal, rows: &[E], prefix: usize) -> TestResult {
    let report = crate::analyze_incident_events(rows);
    check_assert_eq!(report.failure_found, prefix == 4);
    check_assert_eq!(
        report.failure_code,
        if prefix == 4 { "RunKilled" } else { "" }
    );
    let effects: Vec<_> = report.side_effects.iter().map(effect).collect();
    let expected: &[_] = match prefix {
        1 => &[],
        3 => &[(1, 2, "failed")],
        4 => &[(1, 2, "failed"), (2, 2, "unknown")],
        _ => return Err("unexpected ticket prefix".into()),
    };
    check_assert_eq!(effects, expected);
    reject_conflict(db, rows)
}

fn reject_conflict(db: &FjallJournal, rows: &[E]) -> TestResult {
    // Same key, different ticket must not replace the unresolved action.
    let retry = JournalWriterQueue::new(1, 1, StorageLimits::DEFAULT)?;
    retry.enqueue_journaled(scheduled(0, 9))?;
    let result = retry.flush_batch_durable(db);
    check_condition!(
        matches!(result, Err(crate::JournalError::DuplicateEvent { run, seq })
        if run == RUN && seq == EventSeq::new(0))
    );
    check_assert_eq!(db.events_for_run_full(RUN)?, rows);
    Ok(())
}

fn effect(e: &crate::SideEffect) -> (u16, u16, &'static str) {
    let label = match e.certainty {
        Certainty::Failed => "failed",
        Certainty::Unknown => "unknown",
        Certainty::Confirmed => "confirmed",
    };
    (e.step, e.action, label)
}
