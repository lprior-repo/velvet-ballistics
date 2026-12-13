//! Snapshot-at-arbitrary-cut-point `k` + tail recovery equivalence laws on
//! Fjall (block 4).

use proptest::prelude::*;

use vb_core::{RunId, SlotIdx, SlotValue, StepIdx, StepState, Taint};
use vb_storage::recovery::{
    ActionReplayTracker, RecoveryError, RecoveryFrameSeed, RecoveryFrameSeedProduct, RunSnapshot,
    hydrate_run_frame, load_snapshot, recover_full_journal, recover_raw_runtime_frame_seed,
    recover_runtime_frame_seed, recover_snapshot_plus_tail,
};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

use super::strategies::{
    arb_digest, arb_recovery_step_op, arb_terminal_choice, build_valid_run_events,
};

// ---------------------------------------------------------------------------
// 4. Snapshot-at-Arbitrary-Cut-Point k + Tail Recovery Equivalence on Fjall
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn fjall_snapshot_at_arbitrary_cut_point_plus_tail_matches_full_recovery_frame_seed(
        run_raw in 1u64..=1_000_000u64,
        workflow in arb_digest(),
        ops in prop::collection::vec(arb_recovery_step_op(), 1..=10),
        terminal in arb_terminal_choice(),
        cut_seed in any::<usize>(),
        snap_slots in prop::collection::vec(any::<u8>(), 0..=32),
        snap_taint in prop::collection::vec(any::<u8>(), 0..=32),
    ) {
        let run = RunId::new(run_raw);
        let events_opt = build_valid_run_events(run, workflow, &ops, terminal);
        prop_assert!(events_opt.is_some());
        let Some(events) = events_opt else {
            return Ok(());
        };
        prop_assert!(!events.is_empty());

        let cut_opt = cut_seed.checked_rem(events.len());
        prop_assert!(cut_opt.is_some());
        let Some(cut_idx) = cut_opt else {
            return Ok(());
        };
        let cut_seq_res = u64::try_from(cut_idx);
        prop_assert!(cut_seq_res.is_ok());
        let Ok(cut_seq_u64) = cut_seq_res else {
            return Ok(());
        };
        let cut_seq = EventSeq::new(cut_seq_u64);

        let snapshot = RunSnapshot {
            run,
            seq: cut_seq,
            workflow,
            slots: snap_slots,
            taint: snap_taint,
        };

        let temp_res = tempfile::tempdir();
        prop_assert!(temp_res.is_ok());
        let Ok(temp) = temp_res else {
            return Ok(());
        };

        // Write full event sequence and persist snapshot at arbitrary cut point k,
        // then drop the journal to force a genuine disk reopen.
        {
            let journal_res = FjallJournal::open(temp.path(), None);
            prop_assert!(journal_res.is_ok());
            let Ok(journal) = journal_res else {
                return Ok(());
            };

            let append_res = journal.append_strict_batch(&events);
            prop_assert!(append_res.is_ok());
            let snap_put_res = journal.put_snapshot(&snapshot);
            prop_assert!(snap_put_res.is_ok());
            let persist_res = journal.persist_strict();
            prop_assert!(persist_res.is_ok());
        }

        // Reopen from disk and verify snapshot-at-k + tail vs full-journal recovery.
        let journal_res = FjallJournal::open(temp.path(), None);
        prop_assert!(journal_res.is_ok());
        let Ok(journal) = journal_res else {
            return Ok(());
        };

        // Full-journal recovery path.
        let mut full_tracker = ActionReplayTracker::new();
        let recovered_full_res = recover_full_journal(&journal, run, &mut full_tracker, &[], &[]);
        prop_assert!(recovered_full_res.is_ok());
        let Ok(recovered_full) = recovered_full_res else {
            return Ok(());
        };
        prop_assert_eq!(&recovered_full, &events);

        let full_raw_seed_res: Result<RecoveryFrameSeed, _> =
            recover_raw_runtime_frame_seed(&journal, run);
        prop_assert!(full_raw_seed_res.is_ok());
        let Ok(full_raw_seed) = full_raw_seed_res else {
            return Ok(());
        };

        let full_product_res: Result<RecoveryFrameSeedProduct, _> =
            recover_runtime_frame_seed(&journal, run);
        prop_assert!(full_product_res.is_ok());
        let Ok(full_product) = full_product_res else {
            return Ok(());
        };

        // Snapshot-at-k + tail recovery path.
        let loaded_snap_res = load_snapshot(&journal, run, cut_seq);
        prop_assert!(loaded_snap_res.is_ok());
        let Ok(loaded_snap) = loaded_snap_res else {
            return Ok(());
        };
        prop_assert_eq!(&loaded_snap, &snapshot);

        let tail_res = journal.events_for_run(run);
        prop_assert!(tail_res.is_ok());
        let Ok(tail_events) = tail_res else {
            return Ok(());
        };

        let pre_len_opt = cut_idx.checked_add(1);
        prop_assert!(pre_len_opt.is_some());
        let Some(pre_len) = pre_len_opt else {
            return Ok(());
        };
        let expected_prefix_opt = recovered_full.get(..pre_len);
        let expected_tail_opt = recovered_full.get(pre_len..);
        prop_assert!(expected_prefix_opt.is_some());
        prop_assert!(expected_tail_opt.is_some());
        let (Some(expected_prefix), Some(expected_tail)) = (expected_prefix_opt, expected_tail_opt) else {
            return Ok(());
        };
        prop_assert_eq!(tail_events.as_slice(), expected_tail);

        let mut tail_tracker = ActionReplayTracker::new();
        let replayed_tail_res =
            recover_snapshot_plus_tail(&loaded_snap, &tail_events, &mut tail_tracker, &[]);
        prop_assert!(replayed_tail_res.is_ok());
        let Ok(replayed_tail) = replayed_tail_res else {
            return Ok(());
        };
        prop_assert_eq!(replayed_tail.as_slice(), expected_tail);

        let mut combined_events = Vec::with_capacity(events.len());
        combined_events.extend_from_slice(expected_prefix);
        combined_events.extend(replayed_tail);

        prop_assert_eq!(combined_events, events);
        prop_assert_eq!(full_raw_seed.summary, full_product.summary());
        prop_assert_eq!(full_raw_seed.summary.run, run);
        prop_assert_eq!(full_raw_seed.summary.workflow, Some(workflow));
    }

    #[test]
    fn hydrate_run_frame_rebuilds_generated_snapshot_and_known_tail(
        run_raw in 1u64..=1_000_000,
        workflow in arb_digest(),
        steps in 1u16..=3,
        overwrite in 0u16..=1,
        retained in any::<i64>(),
        replacement in any::<bool>(),
        secret in any::<bool>(),
    ) {
        let run = RunId::new(run_raw);
        let written = SlotIdx::new(overwrite);
        let other = SlotIdx::new(if overwrite == 0 { 1 } else { 0 });
        let value = SlotValue::I64(retained);
        let new_value = SlotValue::Bool(replacement);
        let taint = if secret { Taint::Secret } else { Taint::DerivedFromSecret };
        let entries = [(written, value, Taint::Clean), (other, value, taint)];
        let overrides = [(written, value, taint)];
        let mut snapshot = RunSnapshot {
            run,
            seq: EventSeq::ZERO,
            workflow,
            slots: postcard::to_allocvec(entries.as_slice())?,
            taint: postcard::to_allocvec(overrides.as_slice())?,
        };
        let mut tail = Vec::new();
        for index in 0..steps {
            let step = StepIdx::new(index);
            let start = u64::from(index).saturating_mul(2).saturating_add(1);
            tail.push(JournalEvent::StepStarted {
                run, seq: EventSeq::new(start), step, attempt: 1,
            });
            tail.push(JournalEvent::StepSucceeded {
                run, seq: EventSeq::new(start.saturating_add(1)), step, output: other,
            });
        }
        let count = u64::from(steps).saturating_mul(2).saturating_add(1);
        tail.push(JournalEvent::SlotWrittenEvent {
            run, seq: EventSeq::new(count), slot: written,
            value: Some(postcard::to_allocvec(&new_value)?), extra: None, attempt: 1,
        });
        let frame = hydrate_run_frame(&snapshot, &tail, run)?;
        prop_assert_eq!(frame.run_id(), run);
        prop_assert_eq!(frame.pc(), StepIdx::ZERO);
        prop_assert_eq!(frame.step_count(), steps);
        prop_assert_eq!(frame.slot_count(), 2);
        prop_assert_eq!(frame.executed(), count);
        prop_assert_eq!(frame.states_snapshot(), vec![StepState::Succeeded; usize::from(steps)]);
        prop_assert_eq!(frame.read_slot(written)?, &new_value);
        prop_assert_eq!(frame.read_slot(other)?, &value);
        prop_assert_eq!(frame.read_taint(written)?, taint);
        prop_assert_eq!(frame.read_taint(other)?, taint);

        snapshot.taint = vec![0xff; 8];
        let corrupt = hydrate_run_frame(&snapshot, &tail, run);
        prop_assert!(matches!(corrupt,
            Err(RecoveryError::CorruptSnapshot { run: id, seq }) if id == run && seq == EventSeq::ZERO
        ), "invalid taint vector must reject the snapshot");
    }
}
