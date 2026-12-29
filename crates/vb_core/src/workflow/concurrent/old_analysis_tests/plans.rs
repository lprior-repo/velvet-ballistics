use crate::ids::{SlotIdx, StepIdx, WorkflowDigest};
use crate::workflow::{
    CompiledInputConstraint, CompiledInputSlot, CompiledNode, CompiledNodeKind as K, Deadline,
    ErrorRouting, InputSlotKind, ResourceContract, WorkflowParts, node,
};
use proptest::prelude::*;

#[derive(Debug, Clone)]
pub(super) enum Block {
    Copy,
    Wait,
    Loop(Vec<Block>),
    /// 0 for_each, 1 together, 2 first success; one body per lane.
    Group(u8, Vec<Vec<Block>>),
}

#[derive(Debug, Clone)]
pub(super) struct Damage {
    node: usize,
    how: u8,
    step: u16,
}

fn blocks(leaf: BoxedStrategy<Block>) -> impl Strategy<Value = Vec<Block>> {
    let block = leaf.prop_recursive(3, 16, 3, |inner| {
        let body = prop::collection::vec(inner, 0..3);
        prop_oneof![
            body.clone().prop_map(Block::Loop),
            body.clone().prop_map(|lane| Block::Group(0, vec![lane])),
            (1_u8..3, prop::collection::vec(body, 1..4))
                .prop_map(|(mode, lanes)| Block::Group(mode, lanes)),
        ]
    });
    prop::collection::vec(block, 1..5)
}

pub(super) fn whole() -> impl Strategy<Value = Vec<Block>> {
    blocks(Just(Block::Copy).boxed())
}

pub(super) fn waiting() -> impl Strategy<Value = Vec<Block>> {
    blocks(prop_oneof![Just(Block::Copy), Just(Block::Wait)].boxed())
}

pub(super) fn damage() -> impl Strategy<Value = Vec<Damage>> {
    let one =
        (0_usize..64, 0_u8..9, 0_u16..64).prop_map(|(node, how, step)| Damage { node, how, step });
    prop::collection::vec(one, 1..4)
}

#[derive(Default)]
struct Plan {
    nodes: Vec<CompiledNode>,
    slots: u16,
}

impl Plan {
    fn slot(&mut self) -> SlotIdx {
        self.slots = self.slots.saturating_add(1);
        SlotIdx::new(self.slots)
    }

    fn at(&self) -> StepIdx {
        StepIdx::new(u16::try_from(self.nodes.len()).unwrap_or(u16::MAX))
    }

    /// Adds a node; `falls` nodes go on to the one behind them.
    fn push(&mut self, kind: K, output: Option<SlotIdx>, falls: bool) -> StepIdx {
        let id = self.at();
        let next = falls.then(|| StepIdx::new(id.get().saturating_add(1)));
        self.nodes.push(node(id, kind, output, next));
        id
    }

    fn set(&mut self, step: StepIdx, kind: K) {
        if let Some(node) = self.nodes.get_mut(step.as_usize()) {
            node.kind = kind;
        }
    }

    fn body(&mut self, body: &[Block]) {
        for block in body {
            match block {
                Block::Copy => self.copy(),
                Block::Wait => {
                    let event = SlotIdx::ZERO;
                    let timeout_slot = Deadline::Slot(event);
                    let output = self.slot();
                    self.push(
                        K::WaitEvent {
                            event,
                            timeout_slot,
                        },
                        Some(output),
                        true,
                    );
                }
                Block::Loop(body) => self.serial(body),
                Block::Group(mode, lanes) => self.group(*mode, lanes),
            }
        }
    }

    fn copy(&mut self) {
        let output = self.slot();
        let source = SlotIdx::ZERO;
        self.push(K::Copy { source }, Some(output), true);
    }

    fn serial(&mut self, blocks: &[Block]) {
        let (iterator_slot, item_slot) = (self.slot(), self.slot());
        let start = self.push(K::Nop, Some(iterator_slot), false);
        let body = self.at();
        self.copy();
        self.body(blocks);
        let done = StepIdx::new(self.at().get().saturating_add(1));
        self.push(
            K::ForEachNext {
                iterator_slot,
                body,
                done,
            },
            Some(item_slot),
            false,
        );
        let output = self.slot();
        self.push(
            K::ForEachJoin {
                output: iterator_slot,
            },
            Some(output),
            true,
        );
        let input = SlotIdx::ZERO;
        self.set(
            start,
            K::ForEachStart {
                input,
                item_slot,
                limit: 2.into(),
                body,
                done,
            },
        );
    }

    fn group(&mut self, mode: u8, lanes: &[Vec<Block>]) {
        let owner = self.push(K::Nop, None, false);
        let mut entries = Vec::new();
        let mut ends = Vec::new();
        for lane in lanes {
            entries.push(self.at());
            self.body(lane);
            ends.push(self.push(
                K::ConcurrentLaneEnd {
                    owner,
                    result: None,
                },
                None,
                true,
            ));
        }
        let output = self.slot();
        let join = self.push(K::ConcurrentGroupJoin { owner }, Some(output), true);
        for end in ends {
            if let Some(node) = self.nodes.get_mut(end.as_usize()) {
                node.routing.next = Some(join).into();
            }
        }
        let item_slot = self.slot();
        let body = entries.first().copied().unwrap_or(join);
        let branches = entries.into_boxed_slice();
        self.set(
            owner,
            match mode {
                0 => K::ForEachConcurrentStart {
                    input: SlotIdx::ZERO,
                    item_slot,
                    limit: 2.into(),
                    at_once: 2.into(),
                    body,
                    join,
                },
                1 => K::TogetherConcurrentStart { branches, join },
                _ => K::FirstSuccessStart { branches, join },
            },
        );
    }

    fn hurt(&mut self, damage: &Damage) {
        let Some(count) = std::num::NonZeroUsize::new(self.nodes.len()) else {
            return;
        };
        let other = self.nodes.get(usize::from(damage.step) % count).cloned();
        let Some(node) = self.nodes.get_mut(damage.node % count) else {
            return;
        };
        let step = StepIdx::new(damage.step);
        match damage.how {
            0 => node.routing.next = Some(step).into(),
            1 => node.routing.next = None.into(),
            2 => node.kind = K::Nop,
            3 => {
                node.kind = K::ConcurrentLaneEnd {
                    owner: step,
                    result: None,
                }
            }
            4 => node.kind = K::ConcurrentGroupJoin { owner: step },
            5 => node.kind = K::Jump { target: step },
            6 => {
                node.routing.error = ErrorRouting::Handler {
                    handler: step,
                    error_slot: None,
                }
            }
            7 => node.id = step,
            _ => node.kind = other.map_or(K::Nop, |other| other.kind),
        }
    }
}

pub(super) fn build(blocks: &[Block], damage: &[Damage]) -> WorkflowParts {
    let mut plan = Plan::default();
    plan.body(blocks);
    plan.push(
        K::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        false,
    );
    for one in damage {
        plan.hurt(one);
    }
    WorkflowParts {
        name: "blocks".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: plan.nodes.into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        step_names: Box::new([]),
        input_slots: Box::new([CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: InputSlotKind::List,
            constraint: CompiledInputConstraint::required(),
        }]),
        slot_count: plan.slots.saturating_add(1),
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
    }
}
