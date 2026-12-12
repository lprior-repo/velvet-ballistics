use super::{
    CompiledNode, CompiledNodeKind, ErrorRouting, NodeContinuation, NodeOutput, NodeRouting,
};
use crate::ids::{SlotIdx, StepIdx};

#[must_use]
pub fn node(
    id: StepIdx,
    kind: CompiledNodeKind,
    output: Option<SlotIdx>,
    next: Option<StepIdx>,
) -> CompiledNode {
    CompiledNode {
        retry: None,
        id,
        output: NodeOutput::from(output),
        routing: NodeRouting {
            next: NodeContinuation::from(next),
            error: ErrorRouting::None,
        },
        kind,
    }
}

#[must_use]
pub fn node_with_handler(
    id: StepIdx,
    kind: CompiledNodeKind,
    output: Option<SlotIdx>,
    next: Option<StepIdx>,
    handler: StepIdx,
    error_slot: Option<SlotIdx>,
) -> CompiledNode {
    CompiledNode {
        retry: None,
        id,
        output: NodeOutput::from(output),
        routing: NodeRouting {
            next: NodeContinuation::from(next),
            error: ErrorRouting::Handler {
                handler,
                error_slot,
            },
        },
        kind,
    }
}
