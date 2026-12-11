#![forbid(unsafe_code)]
//! Slot hydration, taint recovery, and replay error mapping.
//!
//! `RecoveredSlots` is the per-step recovery output: an ordered list of
//! `(slot, value, taint)` triples plus a flag tracking whether every value
//! can be replayed deterministically. Production paths are deterministic
//! replay through the last succeeded step and durable-event fallback.
//!
//! Also provides the `max_step`/`min_step`/`max_slot` combiners, the
//! `RecoveredSlotTaint` helpers, and the `FrameSeedAccumulator` slot
//! recorders.

use vb_core::replay::{ReplayEngine, ReplayError};
use vb_core::value_store::ValueStore;
use vb_core::{CompiledWorkflow, SlotIdx, SlotValue, StepIdx, Taint};

use crate::recovery::types::{RecoveredSlotEntry, RecoveryError, RecoveryResult};

use super::accumulator::FrameSeedAccumulator;

mod taint;

#[cfg(test)]
pub(crate) use taint::legacy_slot_taint;
pub(super) use taint::record_slot_write;

/// Step-index maximum combiner used by the accumulator's step recorders.
pub(super) fn max_step(current: Option<StepIdx>, candidate: StepIdx) -> Option<StepIdx> {
    current.map_or(Some(candidate), |step| Some(step.max(candidate)))
}

/// Step-index minimum combiner used by the accumulator's first-step tracking.
pub(super) fn min_step(current: Option<StepIdx>, candidate: StepIdx) -> Option<StepIdx> {
    current.map_or(Some(candidate), |step| Some(step.min(candidate)))
}

/// Slot-index maximum combiner used by the accumulator's slot recorders.
pub(super) fn max_slot(current: Option<SlotIdx>, candidate: SlotIdx) -> Option<SlotIdx> {
    current.map_or(Some(candidate), |slot| Some(slot.max(candidate)))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RecoveredSlots {
    pub(super) entries: Vec<RecoveredSlotEntry>,
    pub(super) fully_supported: bool,
}

pub(super) fn recover_slots(
    accumulator: &FrameSeedAccumulator,
    workflow: Option<&CompiledWorkflow>,
) -> RecoveryResult<RecoveredSlots> {
    match (workflow, accumulator.last_succeeded_step) {
        (Some(plan), Some(target)) => Ok(merge_recovered_slots(
            recover_slots_through_step(plan, target)?,
            recovered_event_slots(accumulator),
        )),
        (Some(_), None) => Ok(RecoveredSlots::supported(recovered_event_slots(
            accumulator,
        ))),
        (None, _) if accumulator.slot_values.is_empty() => Ok(RecoveredSlots::unsupported()),
        (None, _) => Ok(RecoveredSlots::supported(recovered_event_slots(
            accumulator,
        ))),
    }
}

fn merge_recovered_slots(
    mut base: RecoveredSlots,
    overrides: Vec<RecoveredSlotEntry>,
) -> RecoveredSlots {
    for override_entry in overrides {
        match base
            .entries
            .iter_mut()
            .find(|entry| entry.slot == override_entry.slot)
        {
            Some(entry) => *entry = override_entry,
            None => base.entries.push(override_entry),
        }
    }
    base.entries.sort_by_key(|entry| entry.slot);
    base
}

fn recovered_event_slots(accumulator: &FrameSeedAccumulator) -> Vec<RecoveredSlotEntry> {
    let mut entries: Vec<RecoveredSlotEntry> = accumulator
        .slot_values
        .iter()
        .map(|(slot, value)| RecoveredSlotEntry {
            slot: *slot,
            value: *value,
            taint: accumulator
                .slot_taint
                .get(slot)
                .copied()
                .map_or(Taint::Secret, |taint| taint),
        })
        .collect();
    entries.sort_by_key(|entry| entry.slot);
    entries
}

fn recover_slots_through_step(
    plan: &CompiledWorkflow,
    target: StepIdx,
) -> RecoveryResult<RecoveredSlots> {
    let mut store = ValueStore::new();
    let engine = ReplayEngine::new(plan);
    let frame = match engine.replay_frame_through(target, &mut store) {
        Ok(frame) => frame,
        Err(ReplayError::NonDeterministicStep { step, .. }) if step == target => {
            let mut store = ValueStore::new();
            engine
                .replay_frame_up_to(target, &mut store)
                .map_err(replay_error_to_recovery)?
        }
        Err(error) => return Err(replay_error_to_recovery(error)),
    };
    let slots = initialized_recovered_slots(&frame, target)?;
    Ok(RecoveredSlots::from_replayed(slots))
}

fn initialized_recovered_slots(
    frame: &vb_core::RunFrame,
    target: StepIdx,
) -> RecoveryResult<Vec<RecoveredSlotEntry>> {
    let mut entries: Vec<RecoveredSlotEntry> = frame
        .initialized_slots()
        .map_err(|_| RecoveryError::ReplayDivergence {
            step: target,
            detail: "replay produced invalid slot evidence".to_owned(),
        })?
        .into_iter()
        .map(|(slot, value, taint)| RecoveredSlotEntry { slot, value, taint })
        .collect();
    // Sort by slot index so seeded replay output is deterministic
    // across runs. The source collection's iteration order is not
    // stable, so without this sort the recovered slot vec would
    // differ between runs that share the same event log.
    entries.sort_by_key(|entry| entry.slot);
    Ok(entries)
}

impl RecoveredSlots {
    pub(super) fn supported(entries: Vec<RecoveredSlotEntry>) -> Self {
        Self {
            entries,
            fully_supported: true,
        }
    }

    pub(super) fn unsupported() -> Self {
        Self {
            entries: Vec::new(),
            fully_supported: false,
        }
    }

    pub(super) fn from_replayed(entries: Vec<RecoveredSlotEntry>) -> Self {
        if entries
            .iter()
            .all(|entry| recoverable_slot_value(entry.value))
        {
            Self::supported(entries)
        } else {
            Self::unsupported()
        }
    }
}

fn recoverable_slot_value(value: SlotValue) -> bool {
    matches!(
        value,
        SlotValue::Null
            | SlotValue::Bool(_)
            | SlotValue::I64(_)
            | SlotValue::F64(_)
            | SlotValue::Symbol(_)
    )
}

pub(crate) fn replay_error_to_recovery(error: ReplayError) -> RecoveryError {
    match error {
        ReplayError::StepNotFound { step } => RecoveryError::ReplayDivergence {
            step,
            detail: "replay step not found in compiled workflow".to_owned(),
        },
        ReplayError::NonDeterministicStep { step, kind } => RecoveryError::ReplayDivergence {
            step,
            detail: format!("replay blocked by non-deterministic {kind} step"),
        },
        ReplayError::SlotNotAvailable { slot } => RecoveryError::ReplayDivergence {
            step: StepIdx::ZERO,
            detail: format!("replay required unavailable slot {:?}", slot),
        },
        ReplayError::ExpressionEvalFailed { step } => RecoveryError::ReplayDivergence {
            step,
            detail: "replay expression evaluation failed".to_owned(),
        },
        ReplayError::Internal { reason } => RecoveryError::ReplayDivergence {
            step: StepIdx::ZERO,
            detail: reason.to_owned(),
        },
        // `ReplayError` is `#[non_exhaustive]`; unknown variants
        // map to a generic replay divergence error.
        _ => RecoveryError::ReplayDivergence {
            step: StepIdx::ZERO,
            detail: "unknown replay error".to_owned(),
        },
    }
}

impl FrameSeedAccumulator {
    /// Records a `RunFinished` slot index onto the accumulator, bumping
    /// the maximum slot index and returning the accumulator for chaining.
    pub(super) fn record_slot(mut self, slot: SlotIdx) -> Self {
        self.max_slot_idx = max_slot(self.max_slot_idx, slot);
        self
    }
}

#[cfg(test)]
mod tests {
    use crate::recovery::replay::recover_raw_runtime_frame_seed_from_events;
    use crate::{EventSeq, JournalEvent};
    use vb_core::{RunId, SlotIdx, SlotValue};

    #[test]
    fn record_slot_write_rejects_trailing_postcard_bytes() -> Result<(), String> {
        let run = RunId::new(501);
        let mut bytes = postcard::to_allocvec(&SlotValue::I64(42))
            .map_err(|e| format!("encode slot value: {e}"))?;
        bytes.push(0x99);
        let events = [JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::ZERO,
            slot: SlotIdx::new(0),
            value: Some(bytes),
            extra: None,
            attempt: 1,
        }];
        let seed = recover_raw_runtime_frame_seed_from_events(&events)
            .map_err(|e| format!("recover_raw_runtime_frame_seed_from_events: {e:?}"))?;
        if !seed.unsupported.slot_values || !seed.slots.is_empty() {
            return Err(format!(
                "expected unsupported.slot_values=true and empty slots, got unsupported={:?} slots={:?}",
                seed.unsupported, seed.slots
            ));
        }
        Ok(())
    }
}
