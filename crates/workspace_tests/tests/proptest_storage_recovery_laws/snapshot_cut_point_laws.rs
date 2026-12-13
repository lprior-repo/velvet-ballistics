//! Snapshot-at-arbitrary-cut-point `k` + tail recovery equivalence laws on
//! Fjall (block 4).

use proptest::prelude::*;

use vb_core::RunId;
use vb_storage::recovery::{
    ActionReplayTracker, RecoveryFrameSeed, RecoveryFrameSeedProduct, RunSnapshot, load_snapshot,
    recover_full_journal, recover_raw_runtime_frame_seed,
    recover_raw_runtime_frame_seed_from_events, recover_runtime_frame_seed,
    recover_runtime_frame_seed_from_events, recover_snapshot_plus_tail,
};
use vb_storage::{EventSeq, FjallJournal};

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

        let snap_tail_raw_seed_res =
            recover_raw_runtime_frame_seed_from_events(&combined_events);
        prop_assert!(snap_tail_raw_seed_res.is_ok());
        let Ok(snap_tail_raw_seed) = snap_tail_raw_seed_res else {
            return Ok(());
        };

        let snap_tail_product_res = recover_runtime_frame_seed_from_events(&combined_events);
        prop_assert!(snap_tail_product_res.is_ok());
        let Ok(snap_tail_product) = snap_tail_product_res else {
            return Ok(());
        };

        prop_assert_eq!(snap_tail_raw_seed, full_raw_seed);
        prop_assert_eq!(snap_tail_product, full_product);
    }
}
