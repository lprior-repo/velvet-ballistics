//! JournalReplay uses no schedules and StepStarted-only tails. Cross its
//! successful suffixes with a ticket whose schedule may fall before the cut.
use super::*;
use crate::{recovery::load_snapshot, test_assertions::TestResult};

const RUN: RunId = RunId::new(72_247);
const ACTION: ActionId = ActionId::new(7);
const STEP: StepIdx = StepIdx::ZERO;
const OUTPUT: SlotIdx = SlotIdx::new(1);

fn history() -> TestResult<Vec<JournalEvent>> {
    let ticket = recovery_action_ticket(RUN, STEP, ACTION);
    Ok(vec![
        accepted_event(RUN, EventSeq::ZERO, sample_digest(1)),
        started_event(RUN, EventSeq::new(1), STEP),
        recovery_action_scheduled_ticket_event(
            RUN,
            EventSeq::new(2),
            ticket,
            SlotIdx::ZERO,
            OUTPUT,
        ),
        recovery_action_completed_envelope_event(
            RUN,
            EventSeq::new(3),
            ticket,
            OUTPUT,
            SlotValue::I64(41),
            Taint::Secret,
        )?,
    ])
}

fn reopen(rows: &[JournalEvent], cut: u64, dir: &tempfile::TempDir) -> TestResult<FjallJournal> {
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.append_strict_batch(rows)?;
    journal.put_snapshot(&RunSnapshot {
        run: RUN,
        seq: EventSeq::new(cut),
        workflow: sample_digest(1),
        slots: vec![],
        taint: vec![],
    })?;
    journal.persist_strict()?;
    drop(journal);
    Ok(FjallJournal::open(dir.path(), None)?)
}

#[test]
fn reopened_full_and_snapshot_replay_bind_the_same_completion() -> TestResult {
    let rows = history()?;
    let abi = [(ACTION, sample_digest(0xA1))];
    for cut in [1, 2, 3] {
        let dir = tempfile::tempdir()?;
        let journal = reopen(&rows, cut, &dir)?;
        let snap = load_snapshot(&journal, RUN, EventSeq::new(cut))?;
        let tail = journal.events_for_run(RUN)?;
        check_assert_eq!(tail, rows.get(usize::try_from(cut + 1)?..).ok_or("cut")?);
        let mut full = ActionReplayTracker::new();
        check_assert_eq!(
            recover_full_journal(&journal, RUN, &mut full, &abi, &[])?,
            rows
        );
        check_condition!(full.has_completed(ACTION, STEP));
        check_assert_eq!(
            full.scheduled_slots(ACTION, STEP),
            Some((SlotIdx::ZERO, OUTPUT))
        );
        let mut suffix = ActionReplayTracker::new();
        check_assert_eq!(
            recover_snapshot_plus_tail(&snap, &tail, &mut suffix, &abi)?,
            tail
        );
        check_assert_eq!(suffix.has_completed(ACTION, STEP), cut < 3);
        check_assert_eq!(
            suffix.scheduled_slots(ACTION, STEP),
            (cut == 1).then_some((SlotIdx::ZERO, OUTPUT))
        );
    }
    Ok(())
}

#[test]
fn reopened_ticket_and_completion_each_require_the_expected_abi() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = reopen(&history()?, 2, &dir)?;
    let snap = load_snapshot(&journal, RUN, EventSeq::new(2))?;
    let tail = journal.events_for_run(RUN)?;
    let wrong = [(ACTION, sample_digest(0xA2))];
    let mut full = ActionReplayTracker::new();
    let mut suffix = ActionReplayTracker::new();
    for result in [
        recover_full_journal(&journal, RUN, &mut full, &wrong, &[]),
        recover_snapshot_plus_tail(&snap, &tail, &mut suffix, &wrong),
    ] {
        check_condition!(
            matches!(
                result,
                Err(RecoveryError::ActionAbiMismatch { action_id: ACTION })
            ),
            "{result:?}"
        );
    }
    for tracker in [full, suffix] {
        check_condition!(!tracker.is_resolved(ACTION, STEP));
        check_assert_eq!(tracker.scheduled_slots(ACTION, STEP), None);
    }
    Ok(())
}

#[test]
fn reopened_corrupt_completion_is_refused_on_both_sides_of_the_cut() -> TestResult {
    let mut rows = history()?;
    let Some(JournalEvent::ActionCompletedEnvelope { value_digest, .. }) = rows.last_mut() else {
        return Err("missing completion".into());
    };
    *value_digest = [0; 32];
    let dir = tempfile::tempdir()?;
    let journal = reopen(&rows, 2, &dir)?;
    let snap = load_snapshot(&journal, RUN, EventSeq::new(2))?;
    let tail = journal.events_for_run(RUN)?;
    let abi = [(ACTION, sample_digest(0xA1))];
    let mut full = ActionReplayTracker::new();
    let mut suffix = ActionReplayTracker::new();
    for result in [
        recover_full_journal(&journal, RUN, &mut full, &abi, &[]),
        recover_snapshot_plus_tail(&snap, &tail, &mut suffix, &abi),
    ] {
        check_condition!(
            matches!(result, Err(RecoveryError::ReplayDivergence { step: STEP, ref detail })
            if detail == "action completion value digest mismatch"),
            "{result:?}"
        );
    }
    check_condition!(!full.is_resolved(ACTION, STEP) && !suffix.is_resolved(ACTION, STEP));
    Ok(())
}
