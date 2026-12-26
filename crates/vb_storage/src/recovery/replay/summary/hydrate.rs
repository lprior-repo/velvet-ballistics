#![forbid(unsafe_code)]

use vb_core::replay::{ReplayEngine, ReplayError, ReplaySuspensionOutcome};
use vb_core::value_store::ValueStore;
use vb_core::workflow::CompiledNode;
use vb_core::{CompiledNodeKind, CompiledWorkflow, SlotIdx, SlotValue, StepIdx, Taint};

use crate::recovery::types::{RecoveredSlotEntry, RecoveryError, RecoveryResult};

use super::accumulator::FrameSeedAccumulator;

mod receipts;
mod taint;

pub(super) use receipts::SuspensionReceipts;

#[cfg(test)]
pub(crate) use taint::legacy_slot_taint;
pub(super) use taint::record_slot_write;

pub(super) fn max_step(current: Option<StepIdx>, candidate: StepIdx) -> Option<StepIdx> {
    current.map_or(Some(candidate), |step| Some(step.max(candidate)))
}

pub(super) fn min_step(current: Option<StepIdx>, candidate: StepIdx) -> Option<StepIdx> {
    current.map_or(Some(candidate), |step| Some(step.min(candidate)))
}

pub(super) fn max_slot(current: Option<SlotIdx>, candidate: SlotIdx) -> Option<SlotIdx> {
    current.map_or(Some(candidate), |slot| Some(slot.max(candidate)))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RecoveredSlots {
    pub(super) entries: Vec<RecoveredSlotEntry>,
    pub(super) fully_supported: bool,
}

#[derive(Clone, Copy)]
pub(super) struct InitialReplayState<'a> {
    pub(super) inputs: &'a [(SlotIdx, SlotValue, Taint)],
    pub(super) store: Option<&'a ValueStore>,
}

pub(super) fn recover_slots(
    accumulator: &mut FrameSeedAccumulator,
    workflow: Option<&CompiledWorkflow>,
    receipts: &mut SuspensionReceipts,
    initial: InitialReplayState<'_>,
) -> RecoveryResult<RecoveredSlots> {
    match (workflow, accumulator.last_succeeded_step) {
        (Some(plan), Some(target)) => Ok(merge_recovered_slots(
            recover_slots_through_step(plan, target, accumulator, receipts, initial)?,
            recovered_event_slots(accumulator),
        )),
        (None, _) if accumulator.slot_values.is_empty() => Ok(RecoveredSlots::unsupported()),
        _ => Ok(RecoveredSlots::supported(recovered_event_slots(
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
        .values()
        .map(|capture| capture.entry)
        .collect();
    entries.sort_by_key(|entry| entry.slot);
    entries
}

fn recover_slots_through_step(
    plan: &CompiledWorkflow,
    target: StepIdx,
    accumulator: &mut FrameSeedAccumulator,
    receipts: &mut SuspensionReceipts,
    initial: InitialReplayState<'_>,
) -> RecoveryResult<RecoveredSlots> {
    let mut store = summary_replay_store(plan, initial.store)?;
    receipts.discard_captures_before_wait_failures(plan, accumulator);
    let frame = ReplayEngine::new(plan)
        .replay_frame_at_boundary_with_inputs(target, &mut store, initial.inputs, |node| {
            if let Some((value, taint)) = accumulator.take_action_result(node) {
                return Some(ReplaySuspensionOutcome::ActionResult { value, taint });
            }
            receipts.take(node, plan, accumulator)
        })
        .map_err(replay_error_to_recovery)?;
    let slots = initialized_recovered_slots(&frame, target)?;
    Ok(RecoveredSlots::from_replayed(slots, initial.store))
}

fn summary_replay_store(
    plan: &CompiledWorkflow,
    retained: Option<&ValueStore>,
) -> RecoveryResult<ValueStore> {
    let mut store = retained
        .cloned()
        .unwrap_or_else(|| ValueStore::with_max_slots(plan.resource_contract().max_slots));
    if let Some(metadata) = plan.source_metadata() {
        vb_core::workflow::source_metadata::seed_source_symbols(metadata, &mut store).map_err(
            |error| RecoveryError::ReplayDivergence {
                step: plan.entry(),
                detail: error.to_string(),
            },
        )?;
    }
    Ok(store)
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

    pub(super) fn from_replayed(
        entries: Vec<RecoveredSlotEntry>,
        retained: Option<&ValueStore>,
    ) -> Self {
        // Summary recovery restores the admitted store, not this temporary
        // replay store. Never export arena handles allocated during replay.
        if entries.iter().all(|entry| {
            recoverable_slot_value(entry.value)
                || retained.is_some_and(|store| retained_arena_value(store, entry.value))
        }) {
            Self::supported(entries)
        } else {
            Self::unsupported()
        }
    }
}

fn retained_arena_value(store: &ValueStore, value: SlotValue) -> bool {
    match value {
        SlotValue::List(id) => store.list(id).is_ok(),
        SlotValue::Object(id) => store.object(id).is_ok(),
        SlotValue::Blob(id) => store.blob(id).is_ok(),
        _ => false,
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
        _ => RecoveryError::ReplayDivergence {
            step: StepIdx::ZERO,
            detail: "unknown replay error".to_owned(),
        },
    }
}

impl FrameSeedAccumulator {
    fn take_action_result(&mut self, node: &CompiledNode) -> Option<(SlotValue, Taint)> {
        let CompiledNodeKind::Do { action, input } = node.kind else {
            return None;
        };
        let output = node.output.slot()?;
        if self.action_tracker.scheduled_slots(action, node.id) != Some((input, output)) {
            return None;
        }
        let result = self.action_results.as_mut()?.remove(&(action, node.id))?;
        // A persisted arena ID cannot be used with replay's fresh ValueStore.
        (output == result.slot && recoverable_slot_value(result.value))
            .then_some((result.value, result.taint))
    }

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
