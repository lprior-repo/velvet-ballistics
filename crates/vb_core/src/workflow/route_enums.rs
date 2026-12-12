#![forbid(unsafe_code)]

use crate::ids::{SlotIdx, StepIdx};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BranchContinuation {
    End,
    Target(StepIdx),
}

impl BranchContinuation {
    #[must_use]
    pub const fn step(self) -> Option<StepIdx> {
        match self {
            Self::End => None,
            Self::Target(step) => Some(step),
        }
    }
}

impl From<Option<StepIdx>> for BranchContinuation {
    fn from(target: Option<StepIdx>) -> Self {
        match target {
            Some(step) => Self::Target(step),
            None => Self::End,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Deadline {
    Unset,
    Slot(SlotIdx),
}

impl Deadline {
    #[must_use]
    pub const fn slot(self) -> Option<SlotIdx> {
        match self {
            Self::Unset => None,
            Self::Slot(slot) => Some(slot),
        }
    }
}

impl From<Option<SlotIdx>> for Deadline {
    fn from(slot: Option<SlotIdx>) -> Self {
        match slot {
            Some(slot) => Self::Slot(slot),
            None => Self::Unset,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorSink {
    Discard,
    Slot(SlotIdx),
}

impl ErrorSink {
    #[must_use]
    pub const fn slot(self) -> Option<SlotIdx> {
        match self {
            Self::Discard => None,
            Self::Slot(slot) => Some(slot),
        }
    }
}

impl From<Option<SlotIdx>> for ErrorSink {
    fn from(slot: Option<SlotIdx>) -> Self {
        match slot {
            Some(slot) => Self::Slot(slot),
            None => Self::Discard,
        }
    }
}
