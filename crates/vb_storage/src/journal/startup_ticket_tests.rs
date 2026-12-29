use super::*;
use crate::codec::payload::encode_record_payload;
use vb_core::{ActionId, SeqNo, SlotValue, Taint, action::compute_action_idempotency_key};

// The old ticket ended at capacity. Encode fields explicitly, never through
// the current ActionTicket serializer (which would include fencing_token).
fn historical_payload(id: u64, tag: u16) -> TestResult<Vec<u8>> {
    let run = RunId::new(id);
    let seq = SeqNo::new(2);
    let action = ActionId::new(12);
    let key = compute_action_idempotency_key(run, 1, seq, action);
    let ticket = (run, StepIdx::new(7), seq, action, 1u16, 1u16, key, 2u16);
    let mut body = postcard::to_allocvec(&(tag, run, EventSeq::new(2), ticket))?;
    match tag {
        32 => (),
        34 => body.extend(postcard::to_allocvec(&(1u16, 2u16, [165u8; 32]))?),
        35 => body.extend(completion_tail()?),
        _ => return Err("not a ticket tag".into()),
    }
    Ok(body)
}

fn completion_tail() -> TestResult<Vec<u8>> {
    let value = postcard::to_allocvec(&SlotValue::Bool(true))?;
    Ok(postcard::to_allocvec(&(
        SlotIdx::new(2),
        crate::DurableActionOutcome::Ready,
        &value,
        u32::try_from(value.len())?,
        Taint::Clean,
        *blake3::hash(&value).as_bytes(),
        [165u8; 32],
    ))?)
}

fn seed(journal: &FjallJournal, id: u64, tag: u16, truncate: bool) -> TestResult {
    append_admitted(journal, id)?;
    let mut body = historical_payload(id, tag)?;
    if truncate {
        body.pop().ok_or("missing ticket body")?;
    }
    // Frame after truncation so checksum errors cannot mask codec failures.
    let bytes = encode_record_payload(
        MAGIC_JOURNAL_EVENT,
        RecordKind::from_id(tag).ok_or("tag")?,
        2,
        &body,
        u32::try_from(body.len())?,
    )?;
    journal
        .events
        .insert(run_event_key(RunId::new(id), EventSeq::new(2))?, bytes)?;
    Ok(())
}

#[test]
fn startup_reopens_pre_fencing_ticket_rows_and_isolates_truncation() -> TestResult {
    let dir = tempfile::tempdir()?;
    {
        let journal = FjallJournal::open(dir.path(), None)?;
        for (id, tag) in [(1, 32), (3, 34), (5, 35)] {
            seed(&journal, id, tag, true)?;
            seed(&journal, id + 1, tag, false)?;
        }
        journal.persist_strict()?;
    }
    let journal = FjallJournal::open(dir.path(), None)?;
    let runs = visit(&journal, 3, 4096)?;
    check_assert_eq!(runs.len(), 6);
    for (pair, (id, tag)) in runs.chunks_exact(2).zip([(1, 32), (3, 34), (5, 35)]) {
        let [bad, good] = pair else {
            return Err("expected run pair".into());
        };
        check_assert_eq!((bad.run.get(), good.run.get()), (id, id + 1));
        check_condition!(matches!(
            bad.state,
            StartupRunState::Damaged(JournalError::PostcardDecodeFailed(_))
        ));
        check_condition!(matches!(good.state, StartupRunState::Live));
        check_ticket_read(&journal, good.run, tag)?;
    }
    Ok(())
}

fn check_ticket_read(journal: &FjallJournal, run: RunId, tag: u16) -> TestResult {
    let history = journal.events_for_run(run)?;
    let [_, _, event] = history.as_slice() else {
        return Err("expected full history".into());
    };
    check_assert_eq!(event.record_kind().id(), tag);
    let ticket = match event {
        JournalEvent::ActionAbandoned { ticket, .. }
        | JournalEvent::ActionScheduledTicket { ticket, .. }
        | JournalEvent::ActionCompletedEnvelope { ticket, .. } => ticket,
        _ => return Err("missing ticket".into()),
    };
    check_assert_eq!(ticket.run, run);
    check_assert_eq!(ticket.fencing_token, 0);
    check_assert_eq!(ticket.capacity, 2);
    check_assert_eq!(
        ticket.idempotency_key,
        compute_action_idempotency_key(run, 1, SeqNo::new(2), ActionId::new(12))
    );
    Ok(())
}
