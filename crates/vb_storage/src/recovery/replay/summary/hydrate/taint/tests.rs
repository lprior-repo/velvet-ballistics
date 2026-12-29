use super::*;
use crate::slot_extra::{SLOT_WRITTEN_EXTRA_PREFIX, encode_slot_written_extra};
use crate::test_assertions::TestResult;
use vb_core::RunId;

fn seed() -> FrameSeedAccumulator {
    FrameSeedAccumulator::new(RunId::new(1), EventSeq::new(0), false)
}

#[test]
fn slot_metadata_preserves_envelope_and_remembers_legacy() -> TestResult {
    let slot = SlotIdx::new(2);
    let value = Some(postcard::to_allocvec(&SlotValue::I64(8))?);
    let envelope = encode_slot_written_extra(Taint::Clean, None).map_err(|e| format!("{e:?}"))?;
    let mut acc = seed();
    for (seq, extra, taint, unsupported) in [
        (1, None, Taint::Secret, false),
        (2, Some(vec![7]), Taint::Secret, true),
        (3, Some(envelope), Taint::Clean, true),
    ] {
        let at = EventSeq::new(seq);
        acc = record_slot_write(acc, at, slot, &value, &extra)?;
        let captured = acc.slot_values.get(&slot).ok_or("slot missing")?;
        check_assert_eq!(captured.at, at);
        check_assert_eq!(captured.entry.taint, taint);
        check_assert_eq!(acc.event_slot_taint_unsupported, unsupported);
        check_condition!(!acc.missing_slot_values);
    }
    Ok(())
}

#[test]
fn missing_value_precedes_corrupt_metadata() -> TestResult {
    let slot = SlotIdx::new(2);
    let at = EventSeq::new(1);
    let corrupt = Some(SLOT_WRITTEN_EXTRA_PREFIX.to_vec());
    for value in [None, Some(vec![])] {
        let acc = record_slot_write(seed(), at, slot, &value, &corrupt)?;
        check_condition!(acc.missing_slot_values);
        check_assert_eq!(acc.max_slot_idx, Some(slot));
        check_condition!(acc.slot_values.is_empty());
        check_condition!(!acc.event_slot_taint_unsupported);
    }
    let value = Some(postcard::to_allocvec(&SlotValue::I64(8))?);
    check_condition!(
        matches!(record_slot_write(seed(), at, slot, &value, &corrupt),
        Err(RecoveryError::CorruptSlotTaint { slot: bad }) if bad == slot)
    );
    Ok(())
}
