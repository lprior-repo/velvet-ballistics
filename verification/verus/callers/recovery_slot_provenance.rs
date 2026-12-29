const CALLS: [&str; 2] = ["provenance::resolve_slot_taint_read", "provenance::legacy_label"];

#[path = "crates/vb_storage/src/recovery/hydrate_support.rs"]
mod hydrate_pins {
fn observe_slot_taint_read(
    result: Result<vb_core::Taint, vb_core::CoreError>,
) -> SlotTaintReadObservation {
    match result {
        Ok(taint) => SlotTaintReadObservation::Existing(taint),
        Err(vb_core::CoreError::SlotUninitialized { .. }) => {
            SlotTaintReadObservation::Uninitialized
        }
        Err(_) => SlotTaintReadObservation::Failed,
    }
}

pub(crate) fn resolve_slot_taint_or_fail(
    frame: &vb_core::RunFrame,
    slot: vb_core::SlotIdx,
) -> RecoveryResult<vb_core::Taint> {
    match provenance::resolve_slot_taint_read(observe_slot_taint_read(frame.read_taint(slot))) {
        SlotTaintResolution::Use(taint) => Ok(taint),
        SlotTaintResolution::FailClosed => Err(RecoveryError::SlotTaintReadFailed { slot }),
    }
}
}

#[path = "crates/vb_storage/src/recovery/hydrate_support/apply/slot.rs"]
mod slot_pins {
fn resolve_slot_written_taint(
    frame: &vb_core::RunFrame,
    slot: vb_core::SlotIdx,
    extra: Option<&[u8]>,
) -> RecoveryResult<vb_core::Taint> {
    if let Some(extra_bytes) = extra {
        match crate::slot_extra::decode_slot_written_extra(extra_bytes) {
            Ok(crate::slot_extra::DecodedSlotWrittenExtra::Envelope(envelope)) => {
                return Ok(envelope.taint);
            }
            Ok(crate::slot_extra::DecodedSlotWrittenExtra::LegacyFrameExtra(_)) => {}
            Err(_) => return Err(RecoveryError::CorruptSlotTaint { slot }),
        }
    }
    let uninitialized = matches!(
        frame.read_taint(slot),
        Err(vb_core::CoreError::SlotUninitialized { .. })
    );
    let taint = resolve_slot_taint_or_fail(frame, slot)?;
    Ok(provenance::legacy_label(uninitialized, taint))
}
}
