use crate::ids::StepIdx;
use crate::workflow::{NodeContinuation, NodeOutput, NodeRouting};

use super::super::{
    bounded_error_routing, bounded_slot, bounded_two_node_step, maybe_slot, maybe_step,
};
use super::constructors::Fields;
use super::witness::{Kind, Node, Nodes, Witness};

pub(super) fn fields(count: usize) -> Fields {
    Fields {
        output: NodeOutput::from(maybe_slot()),
        routing: NodeRouting {
            next: NodeContinuation::from(maybe_step(count)),
            error: bounded_error_routing(count),
        },
    }
}

#[derive(Clone, Copy)]
enum Tag {
    Nop,
    Do,
    WaitUntil,
    WaitEvent,
    Ask,
    Finish,
}

fn node(tag: Tag, count: usize) -> Node {
    let fields = fields(count);
    let kind = match tag {
        Tag::Nop => Kind::Nop,
        Tag::Do => Kind::Do {
            action: crate::ids::ActionId::new(kani::any()),
            input: bounded_slot(),
        },
        Tag::WaitUntil => Kind::WaitUntil {
            deadline_slot: bounded_slot(),
        },
        Tag::WaitEvent => Kind::WaitEvent {
            event: bounded_slot(),
            timeout_slot: maybe_slot(),
        },
        Tag::Ask => Kind::Ask {
            prompt: bounded_slot(),
            timeout_slot: maybe_slot(),
        },
        Tag::Finish => Kind::Finish {
            result: bounded_slot(),
        },
    };
    Node { fields, kind }
}

fn one(tag: Tag) -> Witness {
    Witness {
        nodes: Nodes::One(node(tag, 1)),
        entry: StepIdx::new(0),
        contract: kani::any(),
    }
}

fn two(first: Tag, second: Tag) -> Witness {
    Witness {
        nodes: Nodes::Two(node(first, 2), node(second, 2)),
        entry: bounded_two_node_step(),
        contract: kani::any(),
    }
}

fn tag(value: u8) -> Tag {
    match value {
        0 => Tag::Nop,
        1 => Tag::Do,
        2 => Tag::WaitUntil,
        3 => Tag::WaitEvent,
        4 => Tag::Ask,
        _ => Tag::Finish,
    }
}

pub(super) fn case_witness(case: u8) -> Witness {
    // Decode the original 6 singletons and 6x6 row-major pairs before
    // generating fields. Every selector above 42 still selects Finish/Finish.
    match case {
        0 => Witness {
            nodes: Nodes::Empty,
            entry: StepIdx::new(0),
            contract: kani::any(),
        },
        1..=6 => one(tag(case - 1)),
        _ => {
            let pair = case.min(42) - 7;
            two(tag(pair / 6), tag(pair % 6))
        }
    }
}
