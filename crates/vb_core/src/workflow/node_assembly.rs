use super::{
    CompiledNode, CompiledNodeKind, ErrorRouting, NodeContinuation, NodeOutput, NodeRouting,
};
use crate::ids::{SlotIdx, StepIdx};

#[doc = r###"```
use vb_core::ids::StepIdx;
use vb_core::workflow::{CompiledNodeKind, node};

let built = node(StepIdx::new(0), CompiledNodeKind::Nop, None, Some(StepIdx::new(1)));
assert_eq!(built.id, StepIdx::new(0));
```"###]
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

#[doc = r###"```
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::workflow::{CompiledNodeKind, node_with_handler};

let built = node_with_handler(
    StepIdx::new(0),
    CompiledNodeKind::Nop,
    None,
    None,
    StepIdx::new(1),
    Some(SlotIdx::new(2)),
);
assert_eq!(built.routing.error.handler(), Some(StepIdx::new(1)));
```"###]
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
