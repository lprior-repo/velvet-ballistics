mod signal;
mod slot;
mod step;

use super::apply_action::{
    apply_action_completed_envelope, apply_action_completed_event, apply_action_failed,
    apply_action_scheduled, apply_action_scheduled_ticket,
};

use crate::JournalEvent;
use crate::recovery::types::{ActionReplayTracker, RecoveryResult};
use vb_core::{ActionId, WorkflowDigest};

use signal::apply_signal_event;
use slot::apply_slot_written;
use step::apply_step_lifecycle;

/// Categorizes the result of dispatching an event to a category helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApplyOutcome {
    /// Helper handled the event and contributed to the executed count.
    Executed,
    /// Helper handled the event but the caller must not increment (Duplicate skip).
    Skipped,
    /// Helper did not recognize the event variant.
    NotApplicable,
}

/// Applies tail journal events to a mutable RunFrame, tracking action resolution.
///
/// Returns the count of state-affecting events applied.
pub(crate) fn apply_tail_events(
    frame: &mut vb_core::RunFrame,
    tail_events: &[JournalEvent],
    tracker: &mut ActionReplayTracker,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RecoveryResult<u64> {
    frame.set_max_parallel_in_flight(0);
    let mut executed = 0u64;
    for event in tail_events {
        let outcome = match event {
            JournalEvent::StepStarted { .. }
            | JournalEvent::StepSucceeded { .. }
            | JournalEvent::StepFailed { .. } => apply_step_lifecycle(frame, event)?,
            JournalEvent::ActionScheduled { .. } => apply_action_scheduled(frame, event, tracker)?,
            JournalEvent::ActionScheduledTicket { .. } => {
                apply_action_scheduled_ticket(frame, event, tracker, expected_action_abi_digests)?
            }
            JournalEvent::ActionCompletedEvent { .. } => {
                apply_action_completed_event(frame, event, tracker)?
            }
            JournalEvent::ActionCompletedEnvelope { .. } => {
                apply_action_completed_envelope(frame, event, tracker, expected_action_abi_digests)?
            }
            JournalEvent::ActionFailedEvent { .. } => apply_action_failed(frame, event, tracker)?,
            JournalEvent::SlotWrittenEvent { .. } => apply_slot_written(frame, event)?,
            JournalEvent::WaitScheduledEvent { .. }
            | JournalEvent::AskScheduledEvent { .. }
            | JournalEvent::AskTimedOutEvent { .. } => apply_signal_event(frame, event)?,
            _ => ApplyOutcome::NotApplicable,
        };
        if outcome == ApplyOutcome::Executed {
            executed = executed.saturating_add(1);
        }
    }
    Ok(executed)
}

#[cfg(test)]
mod tests {
    use super::apply_tail_events;
    use crate::recovery::types::{ActionReplayTracker, RecoveryError};
    use crate::slot_extra::{SLOT_WRITTEN_EXTRA_PREFIX, encode_slot_written_extra};
    use crate::{EventSeq, JournalEvent};
    use vb_core::{RunFrame, RunId, SlotIdx, SlotValue, StepIdx, Taint};

    fn encode_value(value: &SlotValue) -> Result<Vec<u8>, String> {
        postcard::to_allocvec(value).map_err(|e| format!("slot value encode failed: {e}"))
    }

    #[test]
    fn apply_slot_written_decodes_envelope_taint_for_uninitialized_slots() -> Result<(), String> {
        let run = RunId::new(101);
        let mut frame =
            RunFrame::new(run, StepIdx::ZERO, 1, 2).map_err(|e| format!("frame new: {e:?}"))?;
        let clean_extra = encode_slot_written_extra(Taint::Clean, None)
            .map_err(|e| format!("encode clean extra: {e:?}"))?;
        let derived_extra = encode_slot_written_extra(Taint::DerivedFromSecret, Some(vec![9, 8]))
            .map_err(|e| format!("encode derived extra: {e:?}"))?;
        let events = [
            JournalEvent::SlotWrittenEvent {
                run,
                seq: EventSeq::new(1),
                slot: SlotIdx::new(0),
                value: Some(encode_value(&SlotValue::I64(10))?),
                extra: Some(clean_extra),
                attempt: 1,
            },
            JournalEvent::SlotWrittenEvent {
                run,
                seq: EventSeq::new(2),
                slot: SlotIdx::new(1),
                value: Some(encode_value(&SlotValue::I64(20))?),
                extra: Some(derived_extra),
                attempt: 1,
            },
        ];
        let mut tracker = ActionReplayTracker::new();
        let executed = apply_tail_events(&mut frame, &events, &mut tracker, &[])
            .map_err(|e| format!("apply_tail_events failed: {e:?}"))?;
        if executed != 2 {
            return Err(format!("expected 2 executed events, got {executed}"));
        }
        let taint0 = frame
            .read_taint(SlotIdx::new(0))
            .map_err(|e| format!("read_taint(0) failed: {e:?}"))?;
        let taint1 = frame
            .read_taint(SlotIdx::new(1))
            .map_err(|e| format!("read_taint(1) failed: {e:?}"))?;
        if taint0 != Taint::Clean || taint1 != Taint::DerivedFromSecret {
            return Err(format!(
                "unexpected taints: slot0={taint0:?} slot1={taint1:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn apply_slot_written_rejects_corrupt_envelope_fail_closed() -> Result<(), String> {
        let run = RunId::new(102);
        let slot = SlotIdx::new(0);
        let mut frame =
            RunFrame::new(run, StepIdx::ZERO, 1, 1).map_err(|e| format!("frame new: {e:?}"))?;
        let mut corrupt = SLOT_WRITTEN_EXTRA_PREFIX.to_vec();
        corrupt.extend_from_slice(&[0xFF, 0xFF, 0xFF]);
        let events = [JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(1),
            slot,
            value: Some(encode_value(&SlotValue::Bool(false))?),
            extra: Some(corrupt),
            attempt: 1,
        }];
        let mut tracker = ActionReplayTracker::new();
        let result = apply_tail_events(&mut frame, &events, &mut tracker, &[]);
        if !matches!(result, Err(RecoveryError::CorruptSlotTaint { slot: s }) if s == slot) {
            return Err(format!("expected CorruptSlotTaint, got {result:?}"));
        }
        Ok(())
    }

    #[test]
    fn apply_slot_written_without_envelope_taints_uninitialized_slot_as_secret()
    -> Result<(), String> {
        let run = RunId::new(103);
        let slot = SlotIdx::new(0);
        let mut frame =
            RunFrame::new(run, StepIdx::ZERO, 1, 1).map_err(|e| format!("frame new: {e:?}"))?;
        let events = [JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(1),
            slot,
            value: Some(encode_value(&SlotValue::Bool(false))?),
            extra: None,
            attempt: 1,
        }];
        let mut tracker = ActionReplayTracker::new();
        let _executed = apply_tail_events(&mut frame, &events, &mut tracker, &[])
            .map_err(|e| format!("apply_tail_events failed: {e:?}"))?;
        let taint = frame
            .read_taint(slot)
            .map_err(|e| format!("read_taint failed: {e:?}"))?;
        if taint != Taint::Secret {
            return Err(format!("expected Taint::Secret, got {taint:?}"));
        }
        Ok(())
    }

    #[test]
    fn apply_slot_written_without_envelope_preserves_existing_slot_taint() -> Result<(), String> {
        let run = RunId::new(104);
        let slot = SlotIdx::new(0);
        let mut frame =
            RunFrame::new(run, StepIdx::ZERO, 1, 1).map_err(|e| format!("frame new: {e:?}"))?;
        frame
            .write_slot_with_taint(slot, SlotValue::I64(1), Taint::Clean)
            .map_err(|e| format!("seed slot failed: {e:?}"))?;
        let events = [JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(1),
            slot,
            value: Some(encode_value(&SlotValue::I64(2))?),
            extra: None,
            attempt: 1,
        }];
        let mut tracker = ActionReplayTracker::new();
        let _executed = apply_tail_events(&mut frame, &events, &mut tracker, &[])
            .map_err(|e| format!("apply_tail_events failed: {e:?}"))?;
        let taint = frame
            .read_taint(slot)
            .map_err(|e| format!("read_taint failed: {e:?}"))?;
        if taint != Taint::Clean {
            return Err(format!("expected preserved Taint::Clean, got {taint:?}"));
        }
        Ok(())
    }

    #[test]
    fn apply_slot_written_rejects_trailing_postcard_bytes() -> Result<(), String> {
        let run = RunId::new(105);
        let slot = SlotIdx::new(0);
        let mut frame =
            RunFrame::new(run, StepIdx::ZERO, 1, 1).map_err(|e| format!("frame new: {e:?}"))?;
        let mut bytes = encode_value(&SlotValue::I64(10))?;
        bytes.push(0xAA);
        let events = [JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(1),
            slot,
            value: Some(bytes),
            extra: None,
            attempt: 1,
        }];
        let mut tracker = ActionReplayTracker::new();
        let result = apply_tail_events(&mut frame, &events, &mut tracker, &[]);
        if !matches!(result, Err(RecoveryError::ReplayDivergence { .. })) {
            return Err(format!("expected ReplayDivergence, got {result:?}"));
        }
        Ok(())
    }

    #[test]
    fn decode_snapshot_slots_rejects_trailing_postcard_bytes() -> Result<(), String> {
        let run = RunId::new(106);
        let seq = EventSeq::new(7);
        let entries: &[(SlotIdx, SlotValue, Taint)] =
            &[(SlotIdx::new(0), SlotValue::I64(1), Taint::Clean)];
        let valid =
            postcard::to_allocvec(entries).map_err(|e| format!("encode snapshot slots: {e}"))?;
        let mut trailing_slots = valid.clone();
        trailing_slots.push(0xFF);
        let res_slots = crate::recovery::hydrate_support::decode_snapshot_slots(
            &trailing_slots,
            &valid,
            run,
            seq,
        );
        if !matches!(res_slots, Err(RecoveryError::CorruptSnapshot { run: r, seq: s }) if r == run && s == seq)
        {
            return Err(format!(
                "expected CorruptSnapshot for slots trailing bytes, got {res_slots:?}"
            ));
        }
        let mut trailing_taint = valid.clone();
        trailing_taint.push(0xEE);
        let res_taint = crate::recovery::hydrate_support::decode_snapshot_slots(
            &valid,
            &trailing_taint,
            run,
            seq,
        );
        if !matches!(res_taint, Err(RecoveryError::CorruptSnapshot { run: r, seq: s }) if r == run && s == seq)
        {
            return Err(format!(
                "expected CorruptSnapshot for taint trailing bytes, got {res_taint:?}"
            ));
        }
        Ok(())
    }
}
