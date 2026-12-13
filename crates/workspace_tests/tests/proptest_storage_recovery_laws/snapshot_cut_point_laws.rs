//! Snapshot-at-arbitrary-cut-point `k` + tail recovery equivalence and
//! direct differential hydration laws on Fjall (block 4).

use proptest::prelude::*;

use vb_core::{RunId, SlotIdx, SlotValue, StepIdx, StepState, Taint};
use vb_storage::recovery::{
    hydrate_run_frame, ActionReplayTracker, RecoveryError, RunSnapshot, load_snapshot,
    recover_full_journal, recover_raw_runtime_frame_seed, recover_runtime_frame_seed,
    recover_snapshot_plus_tail,
};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

use super::strategies::{
    RecoveryStepOp, arb_digest, arb_terminal_choice, build_valid_run_events,
};

/// Unwraps a `Result` inside a proptest body, failing the case on error.
macro_rules! ok_or_fail {
    ($res:expr) => {
        match $res {
            Ok(value) => value,
            Err(error) => prop_assert!(false, "{error:?}"),
        }
    };
}

fn arb_step_lifecycle_op() -> impl Strategy<Value = RecoveryStepOp> {
    prop_oneof![Just(RecoveryStepOp::StepStarted), Just(RecoveryStepOp::StepSucceeded), Just(RecoveryStepOp::StepFailed)]
}

fn arb_scalar_slot_op() -> impl Strategy<Value = RecoveryStepOp> {
    prop_oneof![Just(RecoveryStepOp::SlotNull), (any::<bool>()).prop_map(RecoveryStepOp::SlotBool), any::<i64>().prop_map(RecoveryStepOp::SlotI64)]
}

fn arb_scalar_value() -> impl Strategy<Value = SlotValue> {
    prop_oneof![Just(SlotValue::Null), any::<bool>().prop_map(SlotValue::Bool), any::<i64>().prop_map(SlotValue::I64)]
}

fn arb_taint() -> impl Strategy<Value = Taint> {
    prop_oneof![Just(Taint::Clean), Just(Taint::DerivedFromSecret), Just(Taint::Secret), Just(Taint::Random), Just(Taint::TimeDependent)]
}

/// Snapshot-at-arbitrary-cut-point `k` + tail recovery equivalence on Fjall.
proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn fjall_snapshot_at_arbitrary_cut_point_plus_tail_matches_full_recovery(
        run_raw in 1u64..=1_000_000u64,
        workflow in arb_digest(),
        step_ops in prop::collection::vec(arb_step_lifecycle_op(), 1..=6),
        slot_ops in prop::collection::vec(arb_scalar_slot_op(), 1..=6),
        terminal in arb_terminal_choice(),
        cut_seed in any::<usize>(),
        prefix_seed in any::<usize>(),
        value_ov in arb_scalar_value(),
        value_rnd in arb_scalar_value(),
        value_sur in arb_scalar_value(),
        default_taint in arb_taint(),
    ) {
        let run = RunId::new(run_raw);
        let mut ops = step_ops.clone();
        ops.extend_from_slice(&slot_ops);
        let Some(events) = build_valid_run_events(run, workflow, &ops, terminal) else {
            prop_assert!(false, "event generation failed");
            return Ok(());
        };

        // Cut candidates: tails carrying a step lifecycle event and a slot
        // write, so both recovery routes have real evidence to replay.
        let mut candidates: Vec<usize> = Vec::new();
        for k in 0..events.len().saturating_sub(1) {
            let tail = &events[k + 1..];
            let has_step = tail.iter().any(|event| matches!(event, JournalEvent::StepStarted { .. } | JournalEvent::StepSucceeded { .. } | JournalEvent::StepFailed { .. }));
            let has_slot = tail.iter().any(|event| matches!(event, JournalEvent::SlotWrittenEvent { .. }));
            if has_step && has_slot {
                candidates.push(k);
            }
        }
        prop_assert!(!candidates.is_empty(), "no valid cut candidates");
        let cut_pick = cut_seed.checked_rem(candidates.len()).unwrap_or_default();
        let Some(&cut_idx) = candidates.get(cut_pick) else {
            prop_assert!(false, "cut pick out of range");
            return Ok(());
        };
        let cut_seq = EventSeq::new(u64::try_from(cut_idx).unwrap_or_default());

        // Snapshot plan: `ov` is the first tail slot write (the tail
        // overwrites it), `sur` is the first slot the tail never writes (it
        // survives), `rnd` is another surviving slot. The taint vector
        // carries an explicit taint differing from the default for `ov` and
        // `sur`, so ignoring the taint field is detectable.
        let tail_slot_writes: Vec<u16> = events[cut_idx + 1..].iter().filter_map(|event| match event {
            JournalEvent::SlotWrittenEvent { slot, .. } => Some(slot.get()),
            _ => None,
        }).collect();
        let Some(&ov_raw) = tail_slot_writes.first() else {
            prop_assert!(false, "cut tail has no slot write");
            return Ok(());
        };
        let Some(sur_raw) = (0u16..=63).find(|slot| !tail_slot_writes.contains(slot)) else {
            prop_assert!(false, "no free slot for the surviving slot");
            return Ok(());
        };
        let free_slots: Vec<u16> = (0u16..=63).filter(|slot| !tail_slot_writes.contains(slot) && *slot != sur_raw).collect();
        let rnd_pick = prefix_seed.checked_rem(free_slots.len()).unwrap_or_default();
        let Some(&rnd_raw) = free_slots.get(rnd_pick) else {
            prop_assert!(false, "random slot pick out of range");
            return Ok(());
        };
        let explicit_taint = [Taint::Clean, Taint::DerivedFromSecret, Taint::Secret, Taint::Random, Taint::TimeDependent]
            .into_iter().find(|candidate| *candidate != default_taint).unwrap_or(default_taint);

        let prefix_entries = vec![
            (SlotIdx::new(ov_raw), value_ov, default_taint),
            (SlotIdx::new(rnd_raw), value_rnd, default_taint),
            (SlotIdx::new(sur_raw), value_sur, default_taint),
        ];
        let taint_entries = vec![
            (SlotIdx::new(ov_raw), value_ov, explicit_taint),
            (SlotIdx::new(sur_raw), value_sur, explicit_taint),
        ];
        let snapshot = RunSnapshot {
            run,
            seq: cut_seq,
            workflow,
            slots: ok_or_fail!(postcard::to_allocvec(&prefix_entries)),
            taint: ok_or_fail!(postcard::to_allocvec(&taint_entries)),
        };

        // Write the full journal and the snapshot at cut k, then drop the
        // journal to force a genuine disk reopen.
        let temp = ok_or_fail!(tempfile::tempdir());
        {
            let journal = ok_or_fail!(FjallJournal::open(temp.path(), None));
            ok_or_fail!(journal.append_strict_batch(&events));
            ok_or_fail!(journal.put_snapshot(&snapshot));
            ok_or_fail!(journal.persist_strict());
        }
        let journal = ok_or_fail!(FjallJournal::open(temp.path(), None));

        // Full-journal recovery must equal the generated event sequence.
        let mut full_tracker = ActionReplayTracker::new();
        let recovered_full =
            ok_or_fail!(recover_full_journal(&journal, run, &mut full_tracker, &[], &[]));
        prop_assert_eq!(&recovered_full, &events);
        ok_or_fail!(recover_raw_runtime_frame_seed(&journal, run).map(|_| ()));
        ok_or_fail!(recover_runtime_frame_seed(&journal, run).map(|_| ()));

        // Watermark: the loaded snapshot is the persisted snapshot.
        let loaded_snap = ok_or_fail!(load_snapshot(&journal, run, cut_seq));
        prop_assert_eq!(&loaded_snap, &snapshot);

        // Snapshot-aware tail equals the generated tail after cut k.
        let tail_events = ok_or_fail!(journal.events_for_run(run));
        let pre_len = cut_idx.saturating_add(1);
        let expected_tail = &recovered_full[pre_len..];
        prop_assert_eq!(tail_events.as_slice(), expected_tail);

        // Snapshot-plus-tail replay reproduces the same tail, and the
        // combined prefix+tail reconstructs the full journal.
        let mut tail_tracker = ActionReplayTracker::new();
        let replayed_tail = ok_or_fail!(
            recover_snapshot_plus_tail(&loaded_snap, &tail_events, &mut tail_tracker, &[])
        );
        prop_assert_eq!(replayed_tail.as_slice(), expected_tail);
        let mut combined: Vec<JournalEvent> =
            recovered_full.iter().take(pre_len).cloned().collect();
        combined.extend_from_slice(&replayed_tail);
        prop_assert_eq!(&combined, &events);
    }
}

/// Direct hydration: a generated snapshot prefix with explicit taints plus a
/// known tail (steps + slot overwrite) must rebuild the exact frame the
/// generator describes, with no production classifier reconstruction.
proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn hydrate_run_frame_rebuilds_generated_snapshot_and_known_tail(
        run_raw in 1u64..=1_000_000u64,
        workflow in arb_digest(),
        steps in 1u16..=3u16,
        overwrite in 0u16..=1u16,
        value_survive in arb_scalar_value(),
        value_overwrite in arb_scalar_value(),
        taint_survive in arb_taint(),
        taint_overwrite in arb_taint(),
    ) {
        let run = RunId::new(run_raw);
        let overwrite_slot = SlotIdx::new(overwrite);
        let survive_slot = SlotIdx::new(if overwrite == 0 { 1 } else { 0 });

        // Prefix: both slots carry `value_survive` under `taint_survive`;
        // the taint vector explicitly overrides the overwrite slot.
        let prefix_entries = vec![
            (overwrite_slot, value_survive, taint_survive),
            (survive_slot, value_survive, taint_survive),
        ];
        let taint_entries = vec![(overwrite_slot, value_survive, taint_overwrite)];
        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(0),
            workflow,
            slots: ok_or_fail!(postcard::to_allocvec(&prefix_entries)),
            taint: ok_or_fail!(postcard::to_allocvec(&taint_entries)),
        };

        // Known tail: `steps` started+succeeded steps, then a slot write
        // overwriting `overwrite_slot` with `value_overwrite`.
        let encoded_overwrite = ok_or_fail!(postcard::to_allocvec(&value_overwrite));
        let mut tail_events: Vec<JournalEvent> = Vec::new();
        let mut seq = 0u64;
        for step in 0..steps {
            let step_idx = StepIdx::new(step);
            seq = seq.saturating_add(1);
            tail_events.push(JournalEvent::StepStarted {
                run, seq: EventSeq::new(seq), step: step_idx, attempt: 1,
            });
            seq = seq.saturating_add(1);
            tail_events.push(JournalEvent::StepSucceeded {
                run, seq: EventSeq::new(seq), step: step_idx, output: survive_slot,
            });
        }
        seq = seq.saturating_add(1);
        tail_events.push(JournalEvent::SlotWrittenEvent {
            run, seq: EventSeq::new(seq), slot: overwrite_slot,
            value: Some(encoded_overwrite), extra: None, attempt: 1,
        });

        // The hydrated frame must equal the generated ground truth exactly.
        let frame = ok_or_fail!(hydrate_run_frame(&snapshot, &tail_events, run));
        prop_assert_eq!(frame.run_id(), run);
        prop_assert_eq!(frame.pc(), StepIdx::ZERO);
        prop_assert_eq!(frame.step_count(), steps);
        prop_assert_eq!(frame.slot_count(), 2);
        prop_assert_eq!(frame.executed(), u64::from(steps) * 2 + 1);
        prop_assert_eq!(
            &frame.states_snapshot(),
            &vec![StepState::Succeeded; usize::from(steps)]
        );
        let overwrite_cell = (overwrite_slot, value_overwrite, taint_overwrite);
        let survive_cell = (survive_slot, value_survive, taint_survive);
        let expected_cells = if overwrite == 0 {
            vec![overwrite_cell, survive_cell]
        } else {
            vec![survive_cell, overwrite_cell]
        };
        prop_assert_eq!(&ok_or_fail!(frame.initialized_slots()), &expected_cells);

        // Malformed snapshot: valid slots but garbage taint bytes must fail
        // closed with CorruptSnapshot, proving the taint field is decoded.
        let malformed = RunSnapshot {
            run, seq: EventSeq::new(0), workflow,
            slots: snapshot.slots.clone(), taint: vec![0xFF; 8],
        };
        prop_assert!(matches!(
            hydrate_run_frame(&malformed, &tail_events, run),
            Err(RecoveryError::CorruptSnapshot { run: m_run, seq: m_seq })
                if m_run == run && m_seq == EventSeq::new(0)
        ));
    }
}
