use core::num::NonZeroU16;
use vb_core::ids::RunId;
use vb_core::value::{FiniteF64, SlotValue, Taint};

use crate::RuntimeResult;
use crate::shard::types::RunState;

mod shown;
use shown::Shown;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnedCompletionScalar {
    Null,
    Bool(bool),
    I64(i64),
    F64(FiniteF64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionValueObservation {
    Available(OwnedCompletionScalar),
    Restricted,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompletionObservation {
    pub run: RunId,
    pub attempt: NonZeroU16,
    pub result: CompletionValueObservation,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CompletionObservationSlot {
    pub first: Option<CompletionObservation>,
    pub conflict: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObservationPreflightError {
    BufferTooShort { required: usize, provided: usize },
    SlotNotEmpty { index: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObservationConflict {
    MultipleCompletions,
}

#[derive(Debug)]
pub struct ObservedTickOutcome {
    pub execution: RuntimeResult<bool>,
    pub observation: Result<(), ObservationConflict>,
}

#[derive(Default)]
pub(crate) struct CompletionCapture {
    pub(crate) enabled: bool,
    pub(crate) slot: CompletionObservationSlot,
}

impl CompletionCapture {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn capture_terminal(&mut self, run: RunId, state: &RunState) {
        if !self.enabled {
            return;
        }
        if self.slot.first.is_some() {
            self.slot.conflict = true;
            return;
        }
        self.slot.first = Some(CompletionObservation {
            run,
            attempt: state.run_attempt,
            result: observe_result(state),
        });
    }
}

fn observe_result(state: &RunState) -> CompletionValueObservation {
    let Some(slot) = crate::shard::helpers::result_slot_for_finished_run(state) else {
        return CompletionValueObservation::Unavailable;
    };
    let clean = state
        .frame
        .read_taint(slot)
        .ok()
        .map(|taint| taint == Taint::Clean);
    let scalar = state.frame.read_slot(slot).ok().and_then(owned_scalar);
    match (shown::of(clean, scalar.is_some()), scalar) {
        (Shown::Value, Some(scalar)) => CompletionValueObservation::Available(scalar),
        (Shown::Restricted, _) => CompletionValueObservation::Restricted,
        _ => CompletionValueObservation::Unavailable,
    }
}

fn owned_scalar(value: &SlotValue) -> Option<OwnedCompletionScalar> {
    match *value {
        SlotValue::Null => Some(OwnedCompletionScalar::Null),
        SlotValue::Bool(value) => Some(OwnedCompletionScalar::Bool(value)),
        SlotValue::I64(value) => Some(OwnedCompletionScalar::I64(value)),
        SlotValue::F64(value) => Some(OwnedCompletionScalar::F64(value)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "completion_observation_tests.rs"]
mod tests;
