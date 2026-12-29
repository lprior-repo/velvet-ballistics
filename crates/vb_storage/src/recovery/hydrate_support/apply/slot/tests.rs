use super::{RecoveryError, resolve_slot_taint_or_fail, resolve_slot_written_taint};
use crate::slot_extra::{SLOT_WRITTEN_EXTRA_PREFIX, encode_slot_written_extra};
use crate::test_assertions::TestResult;
use vb_core::{RunFrame, RunId, SlotIdx, SlotValue, StepIdx, Taint};

const LABELS: [Taint; 5] = [
    Taint::Clean,
    Taint::Secret,
    Taint::DerivedFromSecret,
    Taint::Random,
    Taint::TimeDependent,
];

#[test]
fn legacy_writes_protect_empty_slots_and_preserve_existing_labels() -> TestResult {
    let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, 1)?;
    let slot = SlotIdx::new(0);
    check_assert_eq!(
        resolve_slot_taint_or_fail(&frame, slot).ok(),
        Some(Taint::Clean)
    );
    for extra in [None, Some(&b"legacy"[..])] {
        check_assert_eq!(
            resolve_slot_written_taint(&frame, slot, extra).ok(),
            Some(Taint::Secret)
        );
    }
    for label in LABELS {
        frame.write_slot_with_taint(slot, SlotValue::Null, label)?;
        for extra in [None, Some(&b"legacy"[..])] {
            check_assert_eq!(
                resolve_slot_written_taint(&frame, slot, extra).ok(),
                Some(label)
            );
        }
    }
    Ok(())
}

#[test]
fn explicit_metadata_precedes_read_failure_without_fallback() -> TestResult {
    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, 1)?;
    let slot = SlotIdx::new(1);
    for label in LABELS {
        let extra = encode_slot_written_extra(label, None).map_err(|e| format!("{e:?}"))?;
        check_assert_eq!(
            resolve_slot_written_taint(&frame, slot, Some(&extra)).ok(),
            Some(label)
        );
    }
    let corrupt = resolve_slot_written_taint(&frame, slot, Some(SLOT_WRITTEN_EXTRA_PREFIX));
    check_condition!(
        matches!(corrupt, Err(RecoveryError::CorruptSlotTaint {slot: s}) if s == slot)
    );
    for extra in [None, Some(&b"legacy"[..])] {
        let failed = resolve_slot_written_taint(&frame, slot, extra);
        check_condition!(
            matches!(failed, Err(RecoveryError::SlotTaintReadFailed {slot: s}) if s == slot)
        );
    }
    Ok(())
}
