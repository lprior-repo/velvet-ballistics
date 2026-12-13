// `lower_canonical_collect` no longer exists;
// the old citation naming `lower_collect` no longer applies.
// DRIFT POLICY: This file MUST be regenerated from the production
//   - lower_set           <- `crates/vb_compile/src/mod_compile_lowering/part_05_ir.rs:43-49`
//   - lower_do            <- `crates/vb_compile/src/mod_compile_lowering/part_05_ir.rs:52-61`
//   - lower_choose        <- part_06.rs:22-51
//   - lower_for_each      <- part_06.rs:54-90
//   - lower_together      <- part_06.rs:93-127
//   - lower_collect       <- bounded_collect.rs:225-242
//   - lower_reduce        <- part_06.rs:126
//   - lower_repeat        <- part_07.rs:17-56
//   - lower_wait          <- part_07.rs:75-95
//   - lower_ask           <- part_07.rs:98-135
//   - lower_finish        <- part_07.rs:138-141
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

// These mirror `crates/vb_core/src/ids/mod.rs:49-54` (StepIdx, SlotIdx,
// `numeric_id!` macro at `crates/vb_core/src/ids/mod.rs:7-35`). The constructors and
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct StepIdx(pub u16);

impl StepIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u16 {
        self.0
    }

    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }

    pub const fn checked_add(self, n: u16) -> Option<Self> {
        match self.0.checked_add(n) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SlotIdx(pub u16);

impl SlotIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u16 {
        self.0
    }

    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ConstIdx(pub u16);

impl ConstIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u16 {
        self.0
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ActionId(pub u16);

impl ActionId {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u16 {
        self.0
    }
}

// WaitKind — mirror of `WaitKind` at part_07.rs:64-72
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WaitKind {
    Until { deadline: SlotIdx },
    Event { event: SlotIdx, timeout: Option<SlotIdx> },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SpecLowerOutcome {
    pub ok: bool,
    pub error_kind: u8,
    pub pre_slot_count: u16,
    pub post_slot_count: u16,
    pub emitted_node_count: u16,
}

pub const SPEC_ERR_NONE: u8 = 0;

pub const SPEC_ERR_LIMIT_EXCEEDED: u8 = 1;

pub const SPEC_ERR_EMPTY_BRANCH_TABLE: u8 = 2;

pub const SPEC_ERR_SLOT_OUT_OF_RANGE: u8 = 3;

pub const SPEC_ERR_STEP_SHAPE: u8 = 4;

pub const SPEC_ERR_STEP_INDEX_OUT_OF_RANGE: u8 = 5;

pub const STEP_NONE: u16 = u16::MAX;

pub const SLOT_NONE: u16 = u16::MAX;

// Production source: part_05_ir.rs:43-49. The body constructs a
#[verifier::external]
pub fn lower_set_projection(
    _id: StepIdx,
    _output: SlotIdx,
    _value: ConstIdx,
    _next_is_some: bool,
    _next_value: u16,
    pre_slot_count: u16,
) -> SpecLowerOutcome {
    SpecLowerOutcome {
        ok: true,
        error_kind: SPEC_ERR_NONE,
        pre_slot_count,
        post_slot_count: pre_slot_count,
        emitted_node_count: 1,
    }
}

// Production source: part_05_ir.rs:52-61. The body calls
#[verifier::external]
pub fn lower_do_projection(
    _id: StepIdx,
    _action: ActionId,
    _input: SlotIdx,
    _output_is_some: bool,
    _output_value: u16,
    _next_is_some: bool,
    _next_value: u16,
    pre_slot_count: u16,
) -> SpecLowerOutcome {
    SpecLowerOutcome {
        ok: true,
        error_kind: SPEC_ERR_NONE,
        pre_slot_count,
        post_slot_count: pre_slot_count.saturating_add(1),
        emitted_node_count: 1,
    }
}

// Production source: part_06.rs:22-51. The body returns
#[verifier::external]
pub fn lower_choose_projection(
    _id: StepIdx,
    branch_count: u16,
    has_otherwise: bool,
    _otherwise_step: u16,
    pre_slot_count: u16,
) -> SpecLowerOutcome {
    if branch_count > 64 {
        SpecLowerOutcome {
            ok: false,
            error_kind: SPEC_ERR_LIMIT_EXCEEDED,
            pre_slot_count,
            post_slot_count: pre_slot_count,
            emitted_node_count: 0,
        }
    } else if branch_count == 0 && !has_otherwise {
        SpecLowerOutcome {
            ok: false,
            error_kind: SPEC_ERR_EMPTY_BRANCH_TABLE,
            pre_slot_count,
            post_slot_count: pre_slot_count,
            emitted_node_count: 0,
        }
    } else {
        SpecLowerOutcome {
            ok: true,
            error_kind: SPEC_ERR_NONE,
            pre_slot_count,
            post_slot_count: pre_slot_count.saturating_add(branch_count),
            emitted_node_count: 1,
        }
    }
}

// Production source: part_06.rs:54-90. The body calls
#[verifier::external]
pub fn lower_for_each_projection(
    _id: StepIdx,
    _input: SlotIdx,
    _item_slot: SlotIdx,
    _limit: u32,
    _body: StepIdx,
    _done: StepIdx,
    pre_slot_count: u16,
) -> SpecLowerOutcome {
    SpecLowerOutcome {
        ok: true,
        error_kind: SPEC_ERR_NONE,
        pre_slot_count,
        post_slot_count: pre_slot_count.saturating_add(2),
        emitted_node_count: 2,
    }
}

// Production source: part_06.rs:93-127. The body attempts
#[verifier::external]
pub fn lower_together_projection(
    _id: StepIdx,
    branch_count: u16,
    _join: StepIdx,
    pre_slot_count: u16,
) -> SpecLowerOutcome {
    if branch_count > u16::MAX {
        SpecLowerOutcome {
            ok: false,
            error_kind: SPEC_ERR_LIMIT_EXCEEDED,
            pre_slot_count,
            post_slot_count: pre_slot_count,
            emitted_node_count: 0,
        }
    } else {
        SpecLowerOutcome {
            ok: true,
            error_kind: SPEC_ERR_NONE,
            pre_slot_count,
            post_slot_count: pre_slot_count.saturating_add(1),
            emitted_node_count: 2,
        }
    }
}

// Production source: bounded_collect.rs:225-242 (`lower_bounded_collect`,
// whose former location is no longer cited). The body validates the
// variable name and capture (bounded_collect.rs:48-70) and the
// body (bounded_collect.rs:72-82), then builds the plan
// (bounded_collect.rs:136-158): resolve the source, record its slot,
// compute edges via `plan_compute_edges` (bounded_collect.rs:96-106),
// validate bounds (bounded_collect.rs:108-124), allocate the
// collector and finish slots (bounded_collect.rs:126-134). It then
// emits `CollectFinish` (bounded_collect.rs:160-223) and returns the finish
// `BranchBindings::lower` (canonical_branch_body.rs:89-123), which
// (bounded_collect.rs:48-70), source resolution
// (bounded_collect.rs:39-46), bounds validation (pages/items,
// bounded_collect.rs:108-124), and body-emission errors
// (bounded_collect.rs:175-199) are not scalar-determined and stay
// failure in `allocate_slot` (part_08.rs:29-38).
#[verifier::external]
pub fn lower_collect_projection(
    id: StepIdx,
    _source: SlotIdx,
    _limit: u32,
    _page_size: u32,
    _body: StepIdx,
    _done: StepIdx,
    body_len: u16,
    pre_slot_count: u16,
) -> SpecLowerOutcome {
    if body_len == 0 {
        return SpecLowerOutcome {
            ok: false,
            error_kind: SPEC_ERR_STEP_SHAPE,
            pre_slot_count,
            post_slot_count: pre_slot_count,
            emitted_node_count: 0,
        };
    }
    let _body_step = match id.checked_add(1) {
        Some(value) => value,
        None => {
            return SpecLowerOutcome {
                ok: false,
                error_kind: SPEC_ERR_LIMIT_EXCEEDED,
                pre_slot_count,
                post_slot_count: pre_slot_count,
                emitted_node_count: 0,
            };
        },
    };
    let advance_n = match body_len.checked_add(1) {
        Some(value) => value,
        None => {
            return SpecLowerOutcome {
                ok: false,
                error_kind: SPEC_ERR_STEP_INDEX_OUT_OF_RANGE,
                pre_slot_count,
                post_slot_count: pre_slot_count,
                emitted_node_count: 0,
            };
        },
    };
    let _advance = match id.checked_add(advance_n) {
        Some(value) => value,
        None => {
            return SpecLowerOutcome {
                ok: false,
                error_kind: SPEC_ERR_LIMIT_EXCEEDED,
                pre_slot_count,
                post_slot_count: pre_slot_count,
                emitted_node_count: 0,
            };
        },
    };
    let done_n = match body_len.checked_add(2) {
        Some(value) => value,
        None => {
            return SpecLowerOutcome {
                ok: false,
                error_kind: SPEC_ERR_STEP_INDEX_OUT_OF_RANGE,
                pre_slot_count,
                post_slot_count: pre_slot_count,
                emitted_node_count: 0,
            };
        },
    };
    let _done_step = match id.checked_add(done_n) {
        Some(value) => value,
        None => {
            return SpecLowerOutcome {
                ok: false,
                error_kind: SPEC_ERR_LIMIT_EXCEEDED,
                pre_slot_count,
                post_slot_count: pre_slot_count,
                emitted_node_count: 0,
            };
        },
    };
    if pre_slot_count as u32 + 3 + body_len as u32 > u16::MAX as u32 {
        return SpecLowerOutcome {
            ok: false,
            error_kind: SPEC_ERR_SLOT_OUT_OF_RANGE,
            pre_slot_count,
            post_slot_count: pre_slot_count,
            emitted_node_count: 0,
        };
    }
    SpecLowerOutcome {
        ok: true,
        error_kind: SPEC_ERR_NONE,
        pre_slot_count,
        post_slot_count: pre_slot_count.saturating_add(3).saturating_add(body_len),
        emitted_node_count: 3u16.saturating_add(body_len),
    }
}

// Production source: part_06.rs:126. The body calls
#[verifier::external]
pub fn lower_reduce_projection(
    _id: StepIdx,
    _input: SlotIdx,
    _accumulator: SlotIdx,
    _initial: ConstIdx,
    _body: StepIdx,
    _done: StepIdx,
    pre_slot_count: u16,
) -> SpecLowerOutcome {
    SpecLowerOutcome {
        ok: true,
        error_kind: SPEC_ERR_NONE,
        pre_slot_count,
        post_slot_count: pre_slot_count.saturating_add(2),
        emitted_node_count: 2,
    }
}

// Production source: part_07.rs:17-56. The body attempts
#[verifier::external]
pub fn lower_repeat_projection(
    id: StepIdx,
    _max_attempts: u16,
    _body: StepIdx,
    _done: StepIdx,
    pre_slot_count: u16,
) -> SpecLowerOutcome {
    if id.checked_add(1).is_none() {
        SpecLowerOutcome {
            ok: false,
            error_kind: SPEC_ERR_SLOT_OUT_OF_RANGE,
            pre_slot_count,
            post_slot_count: pre_slot_count,
            emitted_node_count: 0,
        }
    } else {
        SpecLowerOutcome {
            ok: true,
            error_kind: SPEC_ERR_NONE,
            pre_slot_count,
            post_slot_count: pre_slot_count.saturating_add(1),
            emitted_node_count: 3,
        }
    }
}

// Production source: part_07.rs:75-95. The body dispatches on
#[verifier::external]
pub fn lower_wait_projection(
    _id: StepIdx,
    kind: WaitKind,
    pre_slot_count: u16,
) -> SpecLowerOutcome {
    let delta: u16 = match kind {
        WaitKind::Until { .. } => 1,
        WaitKind::Event { timeout: None, .. } => 1,
        WaitKind::Event { timeout: Some(_), .. } => 2,
    };
    SpecLowerOutcome {
        ok: true,
        error_kind: SPEC_ERR_NONE,
        pre_slot_count,
        post_slot_count: pre_slot_count.saturating_add(delta),
        emitted_node_count: 1,
    }
}

// Production source: part_07.rs:98-135. The body attempts
#[verifier::external]
pub fn lower_ask_projection(
    id: StepIdx,
    _prompt: SlotIdx,
    _answer: SlotIdx,
    timeout_is_some: bool,
    pre_slot_count: u16,
) -> SpecLowerOutcome {
    if id.checked_add(1).is_none() {
        SpecLowerOutcome {
            ok: false,
            error_kind: SPEC_ERR_LIMIT_EXCEEDED,
            pre_slot_count,
            post_slot_count: pre_slot_count,
            emitted_node_count: 0,
        }
    } else {
        let delta: u16 = if timeout_is_some {
            3
        } else {
            2
        };
        SpecLowerOutcome {
            ok: true,
            error_kind: SPEC_ERR_NONE,
            pre_slot_count,
            post_slot_count: pre_slot_count.saturating_add(delta),
            emitted_node_count: 2,
        }
    }
}

// Production source: part_07.rs:138-141. The body calls
#[verifier::external]
pub fn lower_finish_projection(
    _id: StepIdx,
    _result: SlotIdx,
    pre_slot_count: u16,
) -> SpecLowerOutcome {
    SpecLowerOutcome {
        ok: true,
        error_kind: SPEC_ERR_NONE,
        pre_slot_count,
        post_slot_count: pre_slot_count.saturating_add(1),
        emitted_node_count: 1,
    }
}

}
