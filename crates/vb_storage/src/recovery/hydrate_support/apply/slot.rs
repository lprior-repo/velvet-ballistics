use super::super::provenance;
use super::super::{decode_postcard_exact, resolve_slot_taint_or_fail};
use super::ApplyOutcome;
use crate::JournalEvent;
use crate::recovery::types::{RecoveryError, RecoveryResult};
use vb_core::RunId;

fn reject_missing_slot_payload(run: RunId) -> RecoveryError {
    RecoveryError::UnsupportedFrameSeed {
        run,
        reason: String::from("slot_values"),
    }
}

fn decode_slot_value(
    bytes: &[u8],
    run: RunId,
    slot: vb_core::SlotIdx,
) -> RecoveryResult<vb_core::SlotValue> {
    decode_postcard_exact(bytes).map_err(|_| RecoveryError::ReplayDivergence {
        step: vb_core::StepIdx::ZERO,
        detail: format!("slot value decode failed for run {:?} slot {:?}", run, slot),
    })
}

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

pub(super) fn apply_slot_written(
    frame: &mut vb_core::RunFrame,
    event: &JournalEvent,
) -> RecoveryResult<ApplyOutcome> {
    let JournalEvent::SlotWrittenEvent {
        run,
        slot,
        value,
        extra,
        ..
    } = event
    else {
        return Ok(ApplyOutcome::NotApplicable);
    };
    let Some(bytes) = value else {
        return Err(reject_missing_slot_payload(*run));
    };
    let slot_value = decode_slot_value(bytes, *run, *slot)?;
    let taint = resolve_slot_written_taint(frame, *slot, extra.as_deref())?;
    write_slot_with_replay_divergence(frame, *slot, slot_value, taint)?;
    Ok(ApplyOutcome::Executed)
}

fn write_slot_with_replay_divergence(
    frame: &mut vb_core::RunFrame,
    slot: vb_core::SlotIdx,
    slot_value: vb_core::SlotValue,
    taint: vb_core::Taint,
) -> RecoveryResult<()> {
    frame
        .write_slot_with_taint(slot, slot_value, taint)
        .map_err(|_| RecoveryError::ReplayDivergence {
            step: vb_core::StepIdx::ZERO,
            detail: "slot write out of bounds".to_owned(),
        })
}

#[cfg(test)]
mod tests;
