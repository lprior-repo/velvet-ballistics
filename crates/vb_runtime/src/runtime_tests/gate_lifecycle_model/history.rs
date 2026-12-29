use super::{GateLifecycleRow, GateReplay, make_gate_replay};
use crate::manual_gate::{GateError, reconstruct_bound_open_gates, reconstruct_open_gates};
use proptest::test_runner::{TestCaseError, TestCaseResult};
use vb_storage::JournalEvent;

pub(super) struct Ledger {
    seq: u64,
    bytes: Option<u64>,
}

impl Ledger {
    pub(super) fn snapshot(replay: &GateReplay) -> Result<Self, TestCaseError> {
        let shard = replay
            .runtime
            .shards
            .first()
            .ok_or_else(|| TestCaseError::fail("missing shard"))?;
        Ok(Self {
            seq: shard.journal_sequence_for(replay.run).get(),
            bytes: shard
                .run_state_get(replay.run)
                .map(|s| s.journal_bytes_written),
        })
    }

    pub(super) fn check(&self, replay: &GateReplay, row: &GateLifecycleRow) -> TestCaseResult {
        let events = replay
            .journal
            .history
            .lock()
            .map_err(|_| TestCaseError::fail("history poisoned"))?
            .clone();
        let suffix = row
            .next_writes
            .strip_prefix(&row.writes)
            .ok_or_else(|| TestCaseError::fail("journal rewound"))?;
        let after = Self::snapshot(replay)?;
        if suffix.starts_with(['O', 'B', 'D']) {
            let last = events
                .iter()
                .rev()
                .find(|event| !matches!(event, JournalEvent::RunFailedEvent { .. }))
                .ok_or_else(|| TestCaseError::fail("missing gate write"))?;
            assert_eq!(last.seq().get(), self.seq, "{}", row.case_id);
            if suffix.len() == 1 {
                let size = u64::try_from(postcard::to_allocvec(last)?.len())?;
                assert_eq!(after.seq, self.seq + 1);
                assert_eq!(after.bytes, self.bytes.map(|n| n + size));
            }
        } else if suffix.is_empty() && row.next_phase != "Missing" {
            assert_eq!((after.seq, after.bytes), (self.seq, self.bytes));
        }
        if suffix.ends_with('F') {
            assert!(
                matches!(events.last(),Some(JournalEvent::RunFailedEvent{run,seq,attempt:1}) if *run==replay.run && seq.get()==self.seq+u64::from(suffix.starts_with('D')))
            );
        }
        check_prefix(replay, row, &events)
    }
}

fn check_prefix(
    replay: &GateReplay,
    row: &GateLifecycleRow,
    events: &[JournalEvent],
) -> TestCaseResult {
    // Detaching a live owner is not a journal operation.
    if row.next_phase == "Missing" {
        return Ok(());
    }
    let legacy = reconstruct_open_gates(events)?;
    let bound = reconstruct_bound_open_gates(events)?;
    let live = replay
        .runtime
        .shards
        .first()
        .ok_or_else(|| TestCaseError::fail("missing shard"))?;
    // A budget failure closes the opening without a decision row.
    if row.next_writes == "OF" {
        let Some((JournalEvent::RunFailedEvent { run, .. }, prefix)) = events.split_last() else {
            return Err(TestCaseError::fail("missing legacy budget failure"));
        };
        let pending = reconstruct_open_gates(prefix)?;
        assert!(
            matches!(pending.as_slice(), [open] if open.gate.run == *run),
            "{}",
            row.case_id
        );
        assert!(legacy.is_empty(), "{}", row.case_id);
        assert!(live.open_gates.is_empty());
    }
    assert!(live.open_gates.values().eq(&legacy), "{}", row.case_id);
    assert!(live.bound_open_gates.values().eq(&bound), "{}", row.case_id);
    if let Some(JournalEvent::GateDecisionBoundEvent { record, .. }) = events.last()
        && record.bound_receipt.is_some()
        && bound.is_empty()
    {
        let twice = [events, events].concat();
        assert!(matches!(
            reconstruct_bound_open_gates(&twice),
            Err(GateError::ReplayDuplicateBoundReceipt { .. })
        ));
    }
    if row.next_kind == "None" {
        return Ok(());
    }
    let mut fresh = make_gate_replay(&row.case_id)?;
    let shard = fresh
        .runtime
        .shards
        .first_mut()
        .ok_or_else(|| TestCaseError::fail("missing restart shard"))?;
    shard.restore_open_gates(replay.run, &legacy)?;
    shard.restore_bound_open_gates(replay.run, &bound)?;
    assert_eq!(shard.open_gates, live.open_gates);
    assert_eq!(shard.bound_open_gates, live.bound_open_gates);
    Ok(())
}
