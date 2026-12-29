use super::{COLLECTOR, CollectFrameExtra, CollectStates, EvidenceEvent, SlotValue};
use crate::primitives::collect::hydrate_collect_states_from_recovered_journal;
use vb_core::RunId;
use vb_storage::{EventSeq, JournalEvent};

// Replay the collector writes up to each model cut. Checking only after
// CollectFinish would let its finalization marker hide a missed NextExhausted.
#[derive(Default)]
pub(super) struct PagedCut {
    writes: Vec<JournalEvent>,
    sequence: u64,
}

impl PagedCut {
    pub(super) fn check(
        &mut self,
        run: RunId,
        events: &[EvidenceEvent],
        live: &CollectStates,
    ) -> Result<(), String> {
        self.record(run, events)?;
        let restored = hydrate_collect_states_from_recovered_journal(&self.writes)
            .map_err(|error| error.to_string())?;
        check_assert_eq!(
            restored.capture_state(run, COLLECTOR),
            live.capture_state(run, COLLECTOR)
        );
        check_assert_eq!(
            restored.total_pages_delivered(),
            live.total_pages_delivered()
        );
        check_assert_eq!(restored.total_items_consumed(), live.total_items_consumed());
        Ok(())
    }

    fn record(&mut self, run: RunId, events: &[EvidenceEvent]) -> Result<(), String> {
        for event in events {
            self.sequence = self
                .sequence
                .checked_add(1)
                .ok_or("event sequence overflow")?;
            if let EvidenceEvent::SlotWritten {
                slot: COLLECTOR,
                value,
                taint,
                extra,
            } = *event
            {
                let row = write(run, EventSeq::new(self.sequence), value, taint, extra)?;
                if extra.is_none() {
                    self.reject_wrong_source(run, &row)?;
                }
                self.writes.push(row);
            }
        }
        Ok(())
    }

    fn reject_wrong_source(&self, run: RunId, row: &JournalEvent) -> Result<(), String> {
        let mut prior = hydrate_collect_states_from_recovered_journal(&self.writes)
            .map_err(|error| error.to_string())?;
        let last = prior
            .capture_state(run, COLLECTOR)
            .ok_or("lost last page before NextExhausted")?;
        check_assert_eq!(last.cursor, last.item_count);
        check_assert_ne!(last.current_page, last.source);
        // A taint-only envelope writing the last page instead of the original
        // source is not the modeled terminal write. It must retain the cursor.
        let mut wrong = row.clone();
        let JournalEvent::SlotWrittenEvent { value, .. } = &mut wrong else {
            return Err("expected collector write".into());
        };
        *value = Some(
            postcard::to_allocvec(&SlotValue::List(last.current_page))
                .map_err(|error| error.to_string())?,
        );
        prior
            .hydrate_journal_events(&[wrong])
            .map_err(|error| error.to_string())?;
        check_assert_eq!(prior.capture_state(run, COLLECTOR), Some(last));
        Ok(())
    }
}

fn write(
    run: RunId,
    seq: EventSeq,
    value: SlotValue,
    taint: vb_core::Taint,
    extra: Option<CollectFrameExtra>,
) -> Result<JournalEvent, String> {
    let frame = match extra {
        Some(CollectFrameExtra::Pagination(state)) => {
            Some(postcard::to_allocvec(&state).map_err(|error| error.to_string())?)
        }
        None => None,
        Some(_) => return Err("unexpected finalization before CollectFinish".into()),
    };
    let envelope = vb_storage::encode_slot_written_extra(taint, frame)
        .map_err(|error| format!("collect envelope: {error:?}"))?;
    Ok(JournalEvent::SlotWrittenEvent {
        run,
        seq,
        slot: COLLECTOR,
        value: Some(postcard::to_allocvec(&value).map_err(|error| error.to_string())?),
        extra: Some(envelope),
        attempt: 1,
    })
}
