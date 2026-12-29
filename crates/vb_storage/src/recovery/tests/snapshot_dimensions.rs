use super::{
    EventSeq, JournalEvent, RecoveryError, RunId, SlotIdx, SlotValue, StepIdx, Taint,
    snapshot_with_slots,
};
use crate::recovery::hydrate_support::{
    decode_snapshot_slots, derive_dimensions_from_snapshot_and_tail,
};

#[test]
fn snapshot_slots_and_tail_steps_bound_independent_axes() -> crate::test_assertions::TestResult {
    let run = RunId::new(41);
    let tail = [(1, 7), (2, 3)].map(|(seq, step)| JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        attempt: 1,
    });
    for (slot, expected) in [
        (65_534, Ok((8, u16::MAX, StepIdx::new(3)))),
        (u16::MAX, Err(RecoveryError::FrameDimensionOverflow { run })),
    ] {
        let snapshot = snapshot_with_slots(
            run,
            EventSeq::new(0),
            &[(SlotIdx::new(slot), SlotValue::I64(42), Taint::Clean)],
        )?;
        let slots = decode_snapshot_slots(&snapshot.slots, &snapshot.taint, run, snapshot.seq)?;
        check_assert_eq!(
            derive_dimensions_from_snapshot_and_tail(&snapshot, &tail, run, &slots),
            expected
        );
    }
    Ok(())
}
