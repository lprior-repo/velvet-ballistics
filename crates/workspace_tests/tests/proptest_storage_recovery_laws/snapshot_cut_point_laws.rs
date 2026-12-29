use proptest::prelude::*;

use vb_core::{RunId, SlotIdx, SlotValue, StepIdx, StepState, Taint};
use vb_storage::recovery::{
    ActionReplayTracker, RecoveryError, RecoveryFrameSeed, RecoveryFrameSeedProduct, RunSnapshot,
    hydrate_run_frame, load_snapshot, recover_full_journal, recover_raw_runtime_frame_seed,
    recover_raw_runtime_frame_seed_from_events, recover_runtime_frame_seed,
    recover_runtime_frame_seed_from_events, recover_snapshot_plus_tail,
};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

use super::strategies::{
    arb_digest, arb_recovery_step_op, arb_terminal_choice, build_valid_run_events,
};

fn scalar() -> impl Strategy<Value = SlotValue> {
    prop_oneof![
        Just(SlotValue::Null),
        any::<bool>().prop_map(SlotValue::Bool),
        any::<i64>().prop_map(SlotValue::I64),
    ]
}

fn label() -> impl Strategy<Value = Taint> {
    prop::sample::select(vec![
        Taint::Clean,
        Taint::DerivedFromSecret,
        Taint::Secret,
        Taint::Random,
        Taint::TimeDependent,
    ])
}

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

        let journal_res = FjallJournal::open(temp.path(), None);
        prop_assert!(journal_res.is_ok());
        let Ok(journal) = journal_res else {
            return Ok(());
        };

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

        prop_assert_eq!(&combined_events, &events);
        let raw = recover_raw_runtime_frame_seed_from_events(&combined_events)?;
        let product = recover_runtime_frame_seed_from_events(&combined_events)?;
        prop_assert_eq!(&raw, &full_raw_seed);
        prop_assert_eq!(&product, &full_product);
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

    #[test]
    fn fjall_mixed_tail_preserves_explicit_and_default_taints(
        workflow in arb_digest(),
        prefix in prop::collection::vec(scalar(), 3..=8),
        replacement in scalar(),
        default in label(),
        explicit in label(),
        retained in label(),
        overwrite in 0u16..=1,
    ) {
        prop_assume!(default != explicit && retained != default && explicit != retained);
        let run = RunId::new(1);
        let written = SlotIdx::new(overwrite);
        let survivor = SlotIdx::new(overwrite ^ 1);
        let mut events = vec![JournalEvent::RunAccepted { run, seq: EventSeq::ZERO, workflow }];
        let mut entries = Vec::new();
        for (index, value) in prefix.into_iter().enumerate() {
            let slot = SlotIdx::new(u16::try_from(index)?);
            entries.push((slot, value, default));
            events.push(JournalEvent::SlotWrittenEvent {
                run, seq: EventSeq::new(u64::try_from(events.len())?), slot,
                value: Some(postcard::to_allocvec(&value)?), extra: None, attempt: 1,
            });
        }
        let tail_start = events.len();
        let mut overrides: Vec<_> = entries.iter().take(2).copied().collect();
        for (slot, _, taint) in &mut overrides {
            *taint = if *slot == written { explicit } else { retained };
        }
        let snapshot = RunSnapshot {
            run, workflow, seq: EventSeq::new(u64::try_from(entries.len())?),
            slots: postcard::to_allocvec(&entries)?, taint: postcard::to_allocvec(&overrides)?,
        };
        let step = StepIdx::ZERO;
        let seq = EventSeq::new(u64::try_from(events.len())?);
        events.push(JournalEvent::StepStarted { run, seq, step, attempt: 1 });
        let seq = EventSeq::new(u64::try_from(events.len())?);
        events.push(JournalEvent::SlotWrittenEvent {
            run, seq, slot: written, value: Some(postcard::to_allocvec(&replacement)?), extra: None, attempt: 1,
        });
        let seq = EventSeq::new(u64::try_from(events.len())?);
        events.push(JournalEvent::StepSucceeded { run, seq, step, output: written });
        let temp = tempfile::tempdir()?;
        {
            let journal = FjallJournal::open(temp.path(), None)?;
            journal.append_strict_batch(&events)?;
            journal.put_snapshot(&snapshot)?;
            journal.persist_strict()?;
        }
        let journal = FjallJournal::open(temp.path(), None)?;
        let loaded = load_snapshot(&journal, run, snapshot.seq)?;
        prop_assert_eq!(&loaded, &snapshot);
        let tail = journal.events_for_run(run)?;
        prop_assert_eq!(events.get(tail_start..), Some(tail.as_slice()));
        let frame = hydrate_run_frame(&loaded, &tail, run)?;
        for (slot, value, taint) in &mut entries {
            if *slot == written { *value = replacement; }
            if *slot == written { *taint = explicit; }
            if *slot == survivor { *taint = retained; }
        }
        prop_assert_eq!(frame.initialized_slots()?, entries);
        prop_assert_eq!(frame.states_snapshot(), vec![StepState::Succeeded]);
        prop_assert_eq!(frame.executed(), 3);
    }
}
