#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]
use vstd::prelude::*;


#[verifier::external]
#[path = "production_inner/lower_canonical_collect_production.rs"]
pub mod production_collect;

verus! {

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct StepIdx(pub u16);

impl StepIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    pub open spec fn from_int(value: int) -> Self {
        Self(value as u16)
    }

    pub const fn get(self) -> u16 {
        self.0
    }

    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }

    #[verifier::external]
    pub fn checked_add(self, rhs: u16) -> Option<Self> {
        match self.0.checked_add(rhs) {
            Some(value) => Some(Self(value)),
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
}

#[derive(Clone, Copy)]
pub enum SpecCompileError {
    PrimitiveLoweringLimitExceeded {
        primitive: &'static str,
        field: &'static str,
        value: u64,
        limit: u64,
    },
    StepIndexOutOfRange { value: u64 },
}

pub const SPEC_ERR_NONE: u8 = 0;

pub const SPEC_ERR_LIMIT_EXCEEDED: u8 = 1;

pub const SPEC_ERR_STEP_SHAPE: u8 = 2;

pub const SPEC_ERR_INDEX_RANGE: u8 = 3;

pub const SPEC_ERR_SLOT_RANGE: u8 = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SpecCollectOutcome {
    pub ok: bool,
    pub error_kind: u8,
    pub pre_slot_count: u16,
    pub post_slot_count: u16,
    pub emitted_node_count: u32,
    pub body_offset: u16,
    pub advance_offset: u16,
    pub done_offset: u16,
}

#[verifier::external]
pub fn lower_bounded_collect_projection(
    id: StepIdx,
    body_len: u16,
    body_node_count: u16,
    pre_slot_count: u16,
) -> SpecCollectOutcome {
    if body_len == 0 {
        return SpecCollectOutcome {
            ok: false,
            error_kind: SPEC_ERR_STEP_SHAPE,
            pre_slot_count,
            post_slot_count: pre_slot_count,
            emitted_node_count: 0,
            body_offset: 0,
            advance_offset: 0,
            done_offset: 0,
        };
    }
    let body = match id.0.checked_add(1) {
        Some(value) => value,
        None => {
            return SpecCollectOutcome {
                ok: false,
                error_kind: SPEC_ERR_LIMIT_EXCEEDED,
                pre_slot_count,
                post_slot_count: pre_slot_count,
                emitted_node_count: 0,
                body_offset: 0,
                advance_offset: 0,
                done_offset: 0,
            };
        },
    };
    let advance_n = match body_len.checked_add(1) {
        Some(value) => value,
        None => {
            return SpecCollectOutcome {
                ok: false,
                error_kind: SPEC_ERR_INDEX_RANGE,
                pre_slot_count,
                post_slot_count: pre_slot_count,
                emitted_node_count: 0,
                body_offset: 0,
                advance_offset: 0,
                done_offset: 0,
            };
        },
    };
    let advance = match id.0.checked_add(advance_n) {
        Some(value) => value,
        None => {
            return SpecCollectOutcome {
                ok: false,
                error_kind: SPEC_ERR_LIMIT_EXCEEDED,
                pre_slot_count,
                post_slot_count: pre_slot_count,
                emitted_node_count: 0,
                body_offset: 0,
                advance_offset: 0,
                done_offset: 0,
            };
        },
    };
    let done_n = match body_len.checked_add(2) {
        Some(value) => value,
        None => {
            return SpecCollectOutcome {
                ok: false,
                error_kind: SPEC_ERR_INDEX_RANGE,
                pre_slot_count,
                post_slot_count: pre_slot_count,
                emitted_node_count: 0,
                body_offset: 0,
                advance_offset: 0,
                done_offset: 0,
            };
        },
    };
    let done = match id.0.checked_add(done_n) {
        Some(value) => value,
        None => {
            return SpecCollectOutcome {
                ok: false,
                error_kind: SPEC_ERR_LIMIT_EXCEEDED,
                pre_slot_count,
                post_slot_count: pre_slot_count,
                emitted_node_count: 0,
                body_offset: 0,
                advance_offset: 0,
                done_offset: 0,
            };
        },
    };
    if pre_slot_count.checked_add(3).is_none() {
        return SpecCollectOutcome {
            ok: false,
            error_kind: SPEC_ERR_SLOT_RANGE,
            pre_slot_count,
            post_slot_count: pre_slot_count,
            emitted_node_count: 0,
            body_offset: 0,
            advance_offset: 0,
            done_offset: 0,
        };
    }
    SpecCollectOutcome {
        ok: true,
        error_kind: SPEC_ERR_NONE,
        pre_slot_count,
        post_slot_count: pre_slot_count.saturating_add(3),
        emitted_node_count: u32::from(body_node_count).saturating_add(3),
        body_offset: body,
        advance_offset: advance,
        done_offset: done,
    }
}

#[verifier::external]
pub fn lower_bounded_collect_offsets(id: StepIdx, body_len: u16) -> Result<
    (u16, u16, u16),
    SpecCompileError,
> {
    let body = match id.0.checked_add(1) {
        Some(value) => value,
        None => {
            return Err(
                SpecCompileError::PrimitiveLoweringLimitExceeded {
                    primitive: "collect",
                    field: "body",
                    value: id.0 as u64,
                    limit: u16::MAX as u64,
                },
            );
        },
    };
    let advance_n = match body_len.checked_add(1) {
        Some(value) => value,
        None => {
            return Err(SpecCompileError::StepIndexOutOfRange { value: body_len as u64 });
        },
    };
    let advance = match id.0.checked_add(advance_n) {
        Some(value) => value,
        None => {
            return Err(
                SpecCompileError::PrimitiveLoweringLimitExceeded {
                    primitive: "collect",
                    field: "page",
                    value: id.0 as u64,
                    limit: u16::MAX as u64,
                },
            );
        },
    };
    let done_n = match body_len.checked_add(2) {
        Some(value) => value,
        None => {
            return Err(SpecCompileError::StepIndexOutOfRange { value: body_len as u64 });
        },
    };
    let done = match id.0.checked_add(done_n) {
        Some(value) => value,
        None => {
            return Err(
                SpecCompileError::PrimitiveLoweringLimitExceeded {
                    primitive: "collect",
                    field: "done",
                    value: id.0 as u64,
                    limit: u16::MAX as u64,
                },
            );
        },
    };
    Ok((body, advance, done))
}

}
