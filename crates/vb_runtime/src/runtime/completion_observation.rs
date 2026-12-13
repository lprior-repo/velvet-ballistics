use core::num::NonZeroU16;
use vb_core::ids::RunId;
use vb_core::value::{FiniteF64, SlotValue, Taint};

use crate::RuntimeResult;
use crate::shard::types::RunState;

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
    match state.frame.read_taint(slot) {
        Ok(Taint::Clean) => {}
        Ok(_) => return CompletionValueObservation::Restricted,
        Err(_) => return CompletionValueObservation::Unavailable,
    }
    let Ok(value) = state.frame.read_slot(slot) else {
        return CompletionValueObservation::Unavailable;
    };
    let scalar = match *value {
        SlotValue::Null => OwnedCompletionScalar::Null,
        SlotValue::Bool(value) => OwnedCompletionScalar::Bool(value),
        SlotValue::I64(value) => OwnedCompletionScalar::I64(value),
        SlotValue::F64(value) => OwnedCompletionScalar::F64(value),
        _ => return CompletionValueObservation::Unavailable,
    };
    CompletionValueObservation::Available(scalar)
}

#[cfg(test)]
#[path = "completion_observation_tests.rs"]
mod tests;
