#![forbid(unsafe_code)]

use super::CompiledNodeKind;
use crate::ids::{SlotIdx, StepIdx};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledNode {
    pub id: StepIdx,
    pub output: NodeOutput,
    pub routing: NodeRouting,
    pub kind: CompiledNodeKind,
    pub retry: Option<super::CompiledRetryPolicy>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NodeOutput {
    Discard,
    Slot(SlotIdx),
}

impl NodeOutput {
    #[must_use]
    pub const fn slot(self) -> Option<SlotIdx> {
        match self {
            Self::Discard => None,
            Self::Slot(slot) => Some(slot),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeRouting {
    pub next: NodeContinuation,
    pub error: ErrorRouting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NodeContinuation {
    End,
    Step(StepIdx),
}

impl NodeContinuation {
    #[must_use]
    pub const fn step(self) -> Option<StepIdx> {
        match self {
            Self::End => None,
            Self::Step(step) => Some(step),
        }
    }
}

impl From<Option<StepIdx>> for NodeContinuation {
    fn from(next: Option<StepIdx>) -> Self {
        match next {
            Some(step) => Self::Step(step),
            None => Self::End,
        }
    }
}

impl From<Option<SlotIdx>> for NodeOutput {
    fn from(output: Option<SlotIdx>) -> Self {
        match output {
            Some(slot) => Self::Slot(slot),
            None => Self::Discard,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorRouting {
    None,
    Handler {
        handler: StepIdx,
        error_slot: Option<SlotIdx>,
    },
}

impl Serialize for ErrorRouting {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match *self {
            Self::None => (None::<StepIdx>, None::<SlotIdx>).serialize(serializer),
            Self::Handler {
                handler,
                error_slot,
            } => (Some(handler), error_slot).serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for ErrorRouting {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (handler, error_slot) =
            <(Option<StepIdx>, Option<SlotIdx>)>::deserialize(deserializer)?;
        Ok(match handler {
            Some(handler) => Self::Handler {
                handler,
                error_slot,
            },
            None => Self::None,
        })
    }
}

impl ErrorRouting {
    #[must_use]
    pub const fn handler(self) -> Option<StepIdx> {
        match self {
            Self::None => None,
            Self::Handler { handler, .. } => Some(handler),
        }
    }

    #[must_use]
    pub const fn error_slot(self) -> Option<SlotIdx> {
        match self {
            Self::None => None,
            Self::Handler { error_slot, .. } => error_slot,
        }
    }
}

#[cfg(kani)]
impl kani::Arbitrary for NodeOutput {
    fn any() -> Self {
        if kani::any() {
            Self::Slot(SlotIdx::new(kani::any()))
        } else {
            Self::Discard
        }
    }
}

#[cfg(kani)]
impl kani::Arbitrary for NodeContinuation {
    fn any() -> Self {
        if kani::any() {
            Self::Step(StepIdx::new(kani::any()))
        } else {
            Self::End
        }
    }
}

#[cfg(kani)]
impl kani::Arbitrary for ErrorRouting {
    fn any() -> Self {
        if kani::any() {
            Self::Handler {
                handler: StepIdx::new(kani::any()),
                error_slot: kani::any(),
            }
        } else {
            Self::None
        }
    }
}

#[cfg(kani)]
impl kani::Arbitrary for NodeRouting {
    fn any() -> Self {
        Self {
            next: kani::any(),
            error: kani::any(),
        }
    }
}
