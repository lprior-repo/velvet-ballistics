#![forbid(unsafe_code)]
//! Keeps the result of one run after the shard has released its frame.
//!
//! A shard drops a run as soon as its end is durable. A caller that wants a text, a
//! list or a record must ask for it before the run ends.

use core::num::NonZeroU16;
use vb_core::ids::RunId;
use vb_core::value::{SlotValue, Taint};
use vb_core::value_store::ValueStore;

use crate::shard::types::RunState;

/// What a finished run returned, with the store that its handles point into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinishedResult {
    pub attempt: NonZeroU16,
    pub value: ResultValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultValue {
    Clean {
        value: SlotValue,
        store: Box<ValueStore>,
    },
    /// The result carries a label that forbids showing it.
    Restricted,
    /// The run did not end at a step that names a result.
    Missing,
}

/// One watch. A result leaves it only for the run that was named, and only once.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) enum Watch<T> {
    #[default]
    Idle,
    Waiting(RunId),
    Ready(RunId, T),
}

impl<T> Watch<T> {
    /// Watch `run`. Refused while a result for any run is awaited or not collected.
    pub(crate) fn begin(&mut self, run: RunId) -> bool {
        let idle = matches!(self, Self::Idle);
        if idle {
            *self = Self::Waiting(run);
        }
        idle
    }

    /// Record the end of `run`. Other runs leave the watch as it is.
    pub(crate) fn settle(&mut self, run: RunId, result: impl FnOnce() -> T) {
        if matches!(self, Self::Waiting(watched) if *watched == run) {
            *self = Self::Ready(run, result());
        }
    }

    /// Stop waiting for `run`, which has no result to give.
    pub(crate) fn abandon(&mut self, run: RunId) {
        if matches!(self, Self::Waiting(watched) if *watched == run) {
            *self = Self::Idle;
        }
    }

    /// Hand over the result of `run` and become idle.
    pub(crate) fn take(&mut self, run: RunId) -> Option<T> {
        match core::mem::take(self) {
            Self::Ready(ended, result) if ended == run => Some(result),
            other => {
                *self = other;
                None
            }
        }
    }
}

pub(crate) fn observe(state: &RunState) -> FinishedResult {
    FinishedResult {
        attempt: state.run_attempt,
        value: observed_value(state),
    }
}

fn observed_value(state: &RunState) -> ResultValue {
    let Some(slot) = crate::shard::helpers::result_slot_for_finished_run(state) else {
        return ResultValue::Missing;
    };
    match (state.frame.read_slot(slot), state.frame.read_taint(slot)) {
        (Ok(value), Ok(Taint::Clean)) => ResultValue::Clean {
            value: *value,
            store: Box::new(state.store.clone()),
        },
        (Ok(_), Ok(_)) => ResultValue::Restricted,
        _ => ResultValue::Missing,
    }
}

#[cfg(test)]
#[path = "result_watch_tests.rs"]
mod tests;

#[cfg(kani)]
mod proofs {
    use super::{RunId, Watch};

    fn any_watch() -> Watch<u8> {
        let run = RunId::new(kani::any());
        match kani::any::<u8>() % 3 {
            0 => Watch::Idle,
            1 => Watch::Waiting(run),
            _ => Watch::Ready(run, kani::any()),
        }
    }

    fn copy(watch: &Watch<u8>) -> Watch<u8> {
        match watch {
            Watch::Idle => Watch::Idle,
            Watch::Waiting(run) => Watch::Waiting(*run),
            Watch::Ready(run, result) => Watch::Ready(*run, *result),
        }
    }

    /// From any state, one transition for any run.
    #[kani::proof]
    fn a_result_leaves_only_for_its_run_and_only_once() {
        let mut watch = any_watch();
        let before = copy(&watch);
        let run = RunId::new(kani::any());
        match watch.take(run) {
            Some(result) => {
                kani::assert(before == Watch::Ready(run, result), "named run only");
                kani::assert(watch == Watch::Idle, "collected once");
            }
            None => kani::assert(watch == before, "a refused take changes nothing"),
        }
        kani::cover!(
            matches!(before, Watch::Ready(ended, _) if ended != run),
            "other run"
        );
    }

    #[kani::proof]
    fn no_transition_loses_a_result_or_moves_it_to_another_run() {
        let mut watch = any_watch();
        let before = copy(&watch);
        let (run, result) = (RunId::new(kani::any()), kani::any());
        match kani::any::<u8>() % 3 {
            0 => {
                let accepted = watch.begin(run);
                kani::assert(accepted == (before == Watch::Idle), "one watch at a time");
                let expected = if accepted {
                    Watch::Waiting(run)
                } else {
                    before
                };
                kani::assert(watch == expected, "only an idle watch changes");
            }
            1 => {
                watch.settle(run, || result);
                let awaited = before == Watch::Waiting(run);
                let expected = if awaited {
                    Watch::Ready(run, result)
                } else {
                    before
                };
                kani::assert(watch == expected, "only the awaited run settles");
            }
            _ => {
                watch.abandon(run);
                let awaited = before == Watch::Waiting(run);
                let expected = if awaited { Watch::Idle } else { before };
                kani::assert(watch == expected, "a ready result is kept");
            }
        }
        kani::cover!(matches!(watch, Watch::Ready(..)), "settled");
    }
}
