use super::error::ActionFailure;
use super::payload::ActionOutputReady;
use super::ticket::ActionTicket;
use crate::ids::{ActionId, SlotIdx, StepIdx};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ActionJournalEvent {
    Suspended {
        ticket: ActionTicket,
        attempt: u16,
        action: ActionId,
        input_slot: SlotIdx,
        output_slot: SlotIdx,
        step: StepIdx,
    },
    Completed {
        ticket: ActionTicket,
        attempt: u16,
        output: ActionOutputReady,
    },
    Failed {
        ticket: ActionTicket,
        attempt: u16,
        output_slot: SlotIdx,
        failure: ActionFailure,
    },
}
