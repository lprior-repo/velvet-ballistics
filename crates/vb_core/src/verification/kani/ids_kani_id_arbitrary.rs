#![forbid(unsafe_code)]

use super::{AccessorIdx, ActionId, ConstIdx, EventSeq, ExprIdx, RunId, SeqNo, SlotIdx, StepIdx};
use crate::WorkflowDigest;

impl kani::Arbitrary for RunId {
    fn any() -> Self {
        Self::new(kani::any())
    }
}

impl kani::Arbitrary for SeqNo {
    fn any() -> Self {
        Self::new(kani::any())
    }
}

impl kani::Arbitrary for EventSeq {
    fn any() -> Self {
        Self::new(kani::any())
    }
}

impl kani::Arbitrary for StepIdx {
    fn any() -> Self {
        Self::new(kani::any())
    }
}

impl kani::Arbitrary for SlotIdx {
    fn any() -> Self {
        Self::new(kani::any())
    }
}

impl kani::Arbitrary for ExprIdx {
    fn any() -> Self {
        Self::new(kani::any())
    }
}

impl kani::Arbitrary for AccessorIdx {
    fn any() -> Self {
        Self::new(kani::any())
    }
}

impl kani::Arbitrary for ConstIdx {
    fn any() -> Self {
        Self::new(kani::any())
    }
}

impl kani::Arbitrary for ActionId {
    fn any() -> Self {
        Self::new(kani::any())
    }
}

impl kani::Arbitrary for WorkflowDigest {
    fn any() -> Self {
        Self::from_bytes(kani::any())
    }
}
