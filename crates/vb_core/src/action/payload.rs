use super::contract::ActionContract;
use super::error::{ActionError, ActionFailure, ActionResult};
use super::ticket::ActionTicket;
use crate::ids::{ActionId, RunId, SlotIdx, StepIdx};
use crate::value::{SlotValue, Taint};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionInput {
    pub run: RunId,
    pub step: StepIdx,
    pub action: ActionId,
    pub input: SlotIdx,
    encoded_len: EncodedActionInputLen,
    pub ticket: ActionTicket,
}

#[doc = r###"```compile_fail
use vb_core::action::{ActionContract, EncodedActionInputLen};

fn forge(contract: &ActionContract) {
    let _ = EncodedActionInputLen::from_precomputed_len(1, contract);
}
```"###]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EncodedActionInputLen {
    bytes: u32,
    action: ActionId,
}

impl EncodedActionInputLen {
    fn from_precomputed_len(encoded_len: u32, contract: &ActionContract) -> ActionResult<Self> {
        if encoded_len > contract.max_input_bytes {
            return Err(ActionError::PayloadTooLarge {
                max_bytes: contract.max_input_bytes,
                actual_bytes: encoded_len,
            });
        }
        Ok(Self {
            bytes: encoded_len,
            action: contract.id,
        })
    }

    pub fn from_encoded_payload(
        encoded_payload: &[u8],
        contract: &ActionContract,
    ) -> ActionResult<Self> {
        let encoded_len =
            u32::try_from(encoded_payload.len()).map_err(|_| ActionError::PayloadTooLarge {
                max_bytes: contract.max_input_bytes,
                actual_bytes: u32::MAX,
            })?;
        Self::from_precomputed_len(encoded_len, contract)
    }

    #[must_use]
    pub const fn get(self) -> u32 {
        self.bytes
    }

    #[must_use]
    pub const fn action(self) -> ActionId {
        self.action
    }
}

impl ActionInput {
    pub fn new(
        run: RunId,
        step: StepIdx,
        action: ActionId,
        input: SlotIdx,
        encoded_payload: &[u8],
        contract: &ActionContract,
        ticket: ActionTicket,
    ) -> ActionResult<Self> {
        if contract.id != action {
            return Err(ActionError::InvalidTicket);
        }
        let encoded_len = EncodedActionInputLen::from_encoded_payload(encoded_payload, contract)?;
        Self::from_checked_len(run, step, action, input, encoded_len, ticket)
    }

    fn from_checked_len(
        run: RunId,
        step: StepIdx,
        action: ActionId,
        input: SlotIdx,
        encoded_len: EncodedActionInputLen,
        ticket: ActionTicket,
    ) -> ActionResult<Self> {
        if encoded_len.action() != action
            || ticket.run != run
            || ticket.step != step
            || ticket.action != action
        {
            return Err(ActionError::InvalidTicket);
        }
        Ok(Self {
            run,
            step,
            action,
            input,
            encoded_len,
            ticket,
        })
    }

    #[must_use]
    pub const fn encoded_len(&self) -> u32 {
        self.encoded_len.get()
    }

    #[must_use]
    pub const fn encoded_input_len(&self) -> EncodedActionInputLen {
        self.encoded_len
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionOutput {
    pub output: SlotIdx,
    pub status: ActionOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionOutputReady {
    pub output_slot: SlotIdx,
    pub value: SlotValue,
    pub taint: Taint,
    pub encoded_len: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ActionOutcome {
    Ready(ActionOutputReady),
    Suspended(ActionTicket),
    Failed(ActionFailure),
}
