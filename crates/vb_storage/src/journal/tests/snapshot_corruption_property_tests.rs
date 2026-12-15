use proptest::prelude::*;

fn make_run_id(i: u64) -> RunId {
    RunId::new(i)
}

fn make_digest(bytes: u8) -> WorkflowDigest {
    WorkflowDigest::from_bytes([bytes; 32])
}

proptest! {
    #[test]
    fn ppi_010_snapshot_corruption_always_fails_closed(
        run_val in 10000u64..20000u64,
        snap_seq in 1u64..50u64,
        tail_count in 0usize..5usize,
        corrupt_byte in 0u8..255u8,
        corrupt_offset in 0usize..300usize,
    ) {
        let (_temp, journal) = crate::journal::tests::temp_journal()
            .map_err(|err| TestCaseError::fail(format!("open journal: {err}")))?;
        let run = make_run_id(run_val);
        let workflow = make_digest(0x0A);

        for s in 0..snap_seq {
            journal
                .append_unfsynced(&crate::journal::tests::make_step_started(run, s, u16::try_from(s)?))?;
        }

        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(snap_seq),
            workflow,
            slots: vec![],
            taint: vec![],
        };
        journal.put_snapshot(&snapshot)?;

        for t in 0..tail_count {
            let tail = u64::try_from(t)?;
            let seq = snap_seq.checked_add(1).and_then(|v| v.checked_add(tail))
                .ok_or_else(|| TestCaseError::fail("tail sequence overflow"))?;
            journal
                .append_unfsynced(&crate::journal::tests::make_step_started(run, seq, u16::try_from(seq)?))?;
        }

        let snap_key = crate::keys::run_snapshot_key(run, EventSeq::new(snap_seq))?;
        let snap_value = journal
            .run_snapshot
            .get(snap_key.as_slice())?
            .ok_or_else(|| TestCaseError::fail("missing snapshot"))?;
        let mut corrupt = snap_value.to_vec();

        let target = corrupt_offset.checked_rem(corrupt.len())
            .and_then(|offset| corrupt.get_mut(offset))
            .ok_or_else(|| TestCaseError::fail("empty snapshot"))?;
        *target = if *target == corrupt_byte {
            corrupt_byte ^ 1
        } else {
            corrupt_byte
        };

        journal
            .run_snapshot
            .insert(snap_key.to_vec(), corrupt)?;

        let result = journal.events_for_run(run);
        prop_assert!(
            result.is_err(),
            "corrupted snapshot must fail closed, not fall back to replay"
        );
    }
}

proptest! {
    #[test]
    fn ppi_011_snapshot_slot_taint_preserved(
        run_val in 30000u64..40000u64,
        slot_count in 0usize..10usize,
        slot_value in 0u8..255u8,
    ) {
        let (_temp, journal) = crate::journal::tests::temp_journal()
            .map_err(|err| TestCaseError::fail(format!("open journal: {err}")))?;
        let run = make_run_id(run_val);
        let workflow = make_digest(0x0B);

        let slots: Vec<u8> = (0..slot_count).map(|_| slot_value).collect();
        let taint: Vec<u8> = (0..slot_count).map(|i| {
            if i % 2 == 0 { 0x01 } else { 0x00 }
        }).collect();

        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(0),
            workflow,
            slots: slots.clone(),
            taint: taint.clone(),
        };
        journal.put_snapshot(&snapshot)?;

        let loaded = journal
            .snapshot(run, EventSeq::new(0))?
            .ok_or_else(|| TestCaseError::fail("missing snapshot"))?;

        prop_assert_eq!(loaded.slots, slots, "slots must be preserved");
        prop_assert_eq!(loaded.taint, taint, "taint mask must be preserved");
    }
}

proptest! {
    #[test]
    fn ppi_012_corrupt_snapshot_fails_closed_any_tail_count(
        run_val in 50000u64..60000u64,
        tail_count in 0usize..20usize,
    ) {
        let (_temp, journal) = crate::journal::tests::temp_journal()
            .map_err(|err| TestCaseError::fail(format!("open journal: {err}")))?;
        let run = make_run_id(run_val);
        let workflow = make_digest(0x0C);

        let earlier_snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(1),
            workflow,
            slots: vec![0xA1, 0xB1, 0xC1],
            taint: vec![0, 0, 0],
        };
        journal.put_snapshot(&earlier_snapshot)?;

        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(2),
            workflow,
            slots: vec![0xA2, 0xB2, 0xC2],
            taint: vec![0, 0, 0],
        };
        journal.put_snapshot(&snapshot)?;

        for t in 0..tail_count {
            let seq = 3_u64.checked_add(u64::try_from(t)?)
                .ok_or_else(|| TestCaseError::fail("tail sequence overflow"))?;
            journal
                .append_unfsynced(&crate::journal::tests::make_step_started(run, seq, u16::try_from(seq)?))?;
        }

        let snap_key = crate::keys::run_snapshot_key(run, EventSeq::new(2))?;
        let snap_value = journal
            .run_snapshot
            .get(snap_key.as_slice())?
            .ok_or_else(|| TestCaseError::fail("missing snapshot"))?;
        let mut corrupt = snap_value.to_vec();
        *corrupt.first_mut().ok_or_else(|| TestCaseError::fail("empty snapshot"))? = 0;
        journal
            .run_snapshot
            .insert(snap_key.to_vec(), corrupt)?;

        let result = journal.events_for_run(run);
        prop_assert!(
            result.is_err(),
            "corrupted latest snapshot must fail closed for any tail count, not fall back to earlier snapshot"
        );
    }
}
