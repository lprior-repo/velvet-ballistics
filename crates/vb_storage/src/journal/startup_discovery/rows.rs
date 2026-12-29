use super::{RunScan, StartupAdmission};
use crate::{
    JournalError, JournalEvent,
    codec::{decode_journal_event, validate_replayed_event},
    constants::{
        JOURNAL_KEY_BYTES, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, PREFIX_RUN_EVENT,
    },
    headers::{decode_header_of, run_from_header_key},
    keys::{decode_storage_key, run_event_key, run_prefix_key},
    types::{EventSeq, StorageKey},
};
use fjall::Readable;
use vb_core::RunId;

/// An admission batch starts its history, so an admission is among the first rows.
const ADMISSION_DEPTH: usize = 8;

impl RunScan<'_> {
    pub(super) fn first_admission(
        &self,
        run: RunId,
    ) -> Result<Option<StartupAdmission>, JournalError> {
        let oldest = self.view.prefix(self.events, run_prefix_key(run)?);
        for item in oldest.take(ADMISSION_DEPTH) {
            if let Ok(RowMeaning::Event {
                admission: Some(admission),
                ..
            }) = event_row(item)?.meaning
            {
                return Ok(Some(admission));
            }
        }
        Ok(None)
    }

    pub(super) fn history_behind(&self, run: RunId) -> Result<Option<RunId>, JournalError> {
        let Some(next) = run.get().checked_add(1).map(RunId::new) else {
            return Ok(None);
        };
        let start = run_event_key(next, EventSeq::ZERO)?;
        let first = self.view.range(self.events, start..).next();
        Ok(first.map(event_row).transpose()?.map(|row| row.run))
    }
}

/// A row whose key names a run, with what its value says or why it says nothing.
#[derive(Debug)]
pub(super) struct Row {
    pub(super) run: RunId,
    pub(super) encoded_bytes: usize,
    pub(super) meaning: Result<RowMeaning, JournalError>,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum RowMeaning {
    Header,
    Event {
        admission: Option<StartupAdmission>,
        /// Whether the run is over after this event; nothing when it does not say.
        over: Option<bool>,
        attempt: u16,
    },
}

pub(super) fn lowest_run(header: Option<RunId>, history: Option<RunId>) -> Option<RunId> {
    match (header, history) {
        (Some(header), Some(history)) => Some(header.min(history)),
        (one, other) => one.or(other),
    }
}

pub(super) fn next_header(rows: &mut fjall::Iter) -> Result<Option<Row>, JournalError> {
    let Some(item) = rows.next() else {
        return Ok(None);
    };
    let (key, value) = item.into_inner()?;
    let run = run_from_header_key(key.as_ref())?;
    Ok(Some(Row {
        run,
        encoded_bytes: value.len(),
        meaning: decode_header_of(run, value.as_ref()).map(|_| RowMeaning::Header),
    }))
}

pub(super) fn event_row(item: fjall::Guard) -> Result<Row, JournalError> {
    let (key, value) = item.into_inner()?;
    let Ok(StorageKey::RunEvent { run, seq }) = decode_storage_key(key.as_ref()) else {
        return Err(JournalError::MalformedKeyspaceRow {
            prefix: PREFIX_RUN_EVENT,
            expected_len: JOURNAL_KEY_BYTES,
            actual_len: key.len(),
        });
    };
    Ok(Row {
        run,
        encoded_bytes: value.len(),
        meaning: decode_event_of(run, seq, value.as_ref()),
    })
}

fn decode_event_of(run: RunId, seq: EventSeq, value: &[u8]) -> Result<RowMeaning, JournalError> {
    let (envelope, event) =
        decode_journal_event(value, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES)?;
    if envelope.sequence != seq.get() || event.seq() != seq {
        return Err(JournalError::ReplayKeyMismatch {
            run,
            key_seq: seq.get(),
            payload_seq: event.seq().get(),
        });
    }
    validate_replayed_event(run, seq, &event)?;
    Ok(RowMeaning::Event {
        admission: admission_of(&event),
        over: terminal_update(&event),
        attempt: crate::recovery::run_attempt(std::slice::from_ref(&event)),
    })
}

/// A retry checkpoint stores metadata without changing the preceding run state.
pub(crate) fn terminal_update(event: &JournalEvent) -> Option<bool> {
    (!matches!(event, JournalEvent::RetryCheckpoint { .. }))
        .then(|| crate::recovery::is_terminal_event(event))
}

fn admission_of(event: &JournalEvent) -> Option<StartupAdmission> {
    match event {
        JournalEvent::RunAdmission {
            artifact_digest,
            policy,
            ..
        }
        | JournalEvent::RunAdmissionBudget {
            artifact_digest,
            policy,
            ..
        } => Some(StartupAdmission {
            artifact: *artifact_digest,
            policy: *policy,
        }),
        _ => None,
    }
}
