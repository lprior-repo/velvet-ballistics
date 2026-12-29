#![forbid(unsafe_code)]
use vb_core::{ActionId, ActionTicket, RunId, SeqNo, StepIdx};
use vb_storage::codec::{decode_journal_event, encode_record};
use vb_storage::constants::{
    MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_BYTES,
};
use vb_storage::retry_timer::RetryTimerV1;
use vb_storage::{EventSeq, JournalError, JournalEvent, RecordKind};

type Check = Result<(), Box<dyn std::error::Error>>;

fn event(seq: u64, len: usize) -> JournalEvent {
    let run = RunId::new(42);
    let step = StepIdx::ZERO;
    let action = ActionId::new(1);
    let failed = SeqNo::new(1);
    let failed_ticket = ActionTicket {
        run,
        step,
        seq: failed,
        action,
        run_attempt: 1,
        attempt: 1,
        capacity: 2,
        fencing_token: 1,
        idempotency_key: vb_core::action::compute_step_action_key(run, 1, step, failed, action),
    };
    let checkpoint = vec![3; len];
    JournalEvent::RetryTimerScheduled {
        run,
        seq: EventSeq::new(seq),
        step,
        attempt: 1,
        timer: RetryTimerV1 {
            version: 1,
            failed_ticket,
            next_attempt: 2,
            generation: 1,
            scheduled_unix_ms: 10,
            deadline_unix_ms: 11,
            checkpoint_digest: blake3::hash(&checkpoint).into(),
            checkpoint,
        },
    }
}

fn encode(row: &JournalEvent) -> Result<Vec<u8>, JournalError> {
    encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RetryTimerScheduled,
        row.seq().get(),
        row,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )
}

#[test]
fn retry_timer_envelope_exact_cap_and_one_over() -> Check {
    let limit = usize::try_from(MAX_JOURNAL_EVENT_PAYLOAD_BYTES)?;
    // This probe and both boundary lengths share the three-byte Vec length prefix.
    let probe = limit / 2;
    for seq in [0, 127, 128, 16_384, u64::MAX - 1, u64::MAX] {
        let require = |condition: bool, detail: &str| -> Check {
            if !condition {
                return Err(format!("retry timer seq={seq}: {detail}").into());
            }
            Ok(())
        };
        let overhead = postcard::to_allocvec(&event(seq, probe))?.len() - probe;
        let cap = limit - overhead;
        let exact = event(seq, cap);
        let bytes = encode(&exact)?;
        require(
            bytes.len() == RECORD_HEADER_BYTES + limit,
            "exact record length mismatch",
        )?;
        let decoded =
            decode_journal_event(&bytes, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES);
        if seq == u64::MAX {
            // The reserved sequence is invalid independently of record size.
            require(
                matches!(decoded, Err(JournalError::InvalidEvent)),
                "reserved sequence not refused as InvalidEvent",
            )?;
        } else {
            require(decoded?.1 == exact, "round trip changed exact event")?;
        }
        let over = event(seq, cap + 1);
        require(encode(&over).is_err(), "codec accepted oversized event")?;
        let JournalEvent::RetryTimerScheduled {
            run,
            step,
            attempt,
            timer,
            ..
        } = &over
        else {
            return Err("wrong event".into());
        };
        let raw = postcard::to_allocvec(&(
            u32::from(RecordKind::RetryTimerScheduled.id()),
            run,
            over.seq(),
            step,
            attempt,
            timer,
        ))?;
        require(
            raw.len() == limit + 1,
            "raw event not exactly one byte over",
        )?;
        require(
            postcard::from_bytes::<JournalEvent>(&raw).is_err(),
            "postcard decoded oversized event",
        )?;
        require(
            matches!(
                timer.validate_for_event(*run, over.seq(), *step, *attempt),
                Err(JournalError::InvalidEvent)
            ),
            "oversized timer not refused as InvalidEvent",
        )?;
        if seq == 0 {
            let dir = tempfile::tempdir()?;
            let db = vb_storage::FjallJournal::open(dir.path(), None)?;
            require(
                db.append_strict(&over).is_err(),
                "strict append accepted oversized event",
            )?;
            require(
                db.get_event_bytes(*run, over.seq())?.is_none(),
                "oversized event persisted",
            )?;
            // The codec caps only the payload. A strict write also charges the
            // header against its independent batch budget.
            let budget = vb_storage::batch::DEFAULT_JOURNAL_BATCH_BYTE_LIMIT;
            let strict_cap = usize::try_from(budget)? - RECORD_HEADER_BYTES - overhead;
            let too_big = event(seq, strict_cap + 1);
            require(
                u64::try_from(encode(&too_big)?.len())? == budget + 1,
                "strict probe not one byte over budget",
            )?;
            require(
                matches!(db.append_strict(&too_big),
                Err(JournalError::JournalBatchBytesExceeded { attempted, limit })
                if attempted == budget + 1 && limit == budget),
                "wrong strict budget refusal or byte counts",
            )?;
            require(
                db.get_event_bytes(*run, exact.seq())?.is_none(),
                "over-budget record persisted",
            )?;
            let fits = event(seq, strict_cap);
            let record = encode(&fits)?;
            require(
                u64::try_from(record.len())? == budget,
                "strict record not at budget",
            )?;
            db.append_strict(&fits)?;
            require(
                db.get_event_bytes(*run, fits.seq())?.as_ref() == Some(&record),
                "stored bytes differ at strict budget",
            )?;
            require(
                matches!(timer.validate(), Err(JournalError::InvalidEvent)),
                &format!("unencodable timer accepted at {cap}+1"),
            )?;
        }
        require(
            postcard::to_allocvec(&over).is_err(),
            "postcard accepted one over",
        )?;
    }
    Ok(())
}
