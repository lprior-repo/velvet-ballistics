#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]
use vstd::prelude::*;


#[path = "production_inner/lower_canonical_collect_production.rs"]
pub mod prod_src;

pub use prod_src::{SlotIdx, StepIdx};

verus! {

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SpecCollectIROutcome {
    pub ok: bool,
    pub error_kind: u8,
    pub pre_slot_count: u16,
    pub post_slot_count: u16,
    pub emitted_node_count: u32,
    pub collector_slot: u16,
    pub finish_slot: u16,
    pub start_step_id: u16,
    pub start_source: u16,
    pub start_limit: u32,
    pub start_page_size: u32,
    pub start_body_id: u16,
    pub start_done_id: u16,
    pub body_first_step_id: u16,
    pub body_last_step_id: u16,
    pub body_first_output_slot: u16,
    pub body_last_output_slot: u16,
    pub next_step_id: u16,
    pub next_collector_slot: u16,
    pub next_body_id: u16,
    pub next_done_id: u16,
    pub finish_step_id: u16,
    pub finish_collector_slot: u16,
    pub node_0_kind: u8,
    pub next_kind: u8,
    pub finish_kind: u8,
}

pub const SPEC_ERR_NONE: u8 = 0;

pub const SPEC_ERR_LIMIT_EXCEEDED: u8 = 1;

pub const SPEC_ERR_STEP_SHAPE: u8 = 2;

pub const SPEC_ERR_INDEX_RANGE: u8 = 3;

pub const SPEC_ERR_SLOT_RANGE: u8 = 4;

pub const KIND_COLLECT_START: u8 = 0;

pub const KIND_COLLECT_NEXT: u8 = 1;

pub const KIND_COLLECT_FINISH: u8 = 2;

fn failure_outcome(error_kind: u8, pre_slot_count: u16) -> SpecCollectIROutcome {
    SpecCollectIROutcome {
        ok: false,
        error_kind,
        pre_slot_count,
        post_slot_count: pre_slot_count,
        emitted_node_count: 0,
        collector_slot: 0,
        finish_slot: 0,
        start_step_id: 0,
        start_source: 0,
        start_limit: 0,
        start_page_size: 0,
        start_body_id: 0,
        start_done_id: 0,
        body_first_step_id: 0,
        body_last_step_id: 0,
        body_first_output_slot: 0,
        body_last_output_slot: 0,
        next_step_id: 0,
        next_collector_slot: 0,
        next_body_id: 0,
        next_done_id: 0,
        finish_step_id: 0,
        finish_collector_slot: 0,
        node_0_kind: 0,
        next_kind: 0,
        finish_kind: 0,
    }
}

#[verifier::external]
pub fn lower_bounded_collect_ir_projection(
    id: StepIdx,
    source: SlotIdx,
    limit: u32,
    page_size: u32,
    body_len: u16,
    body_node_count: u16,
    pre_slot_count: u16,
) -> SpecCollectIROutcome {
    if body_len == 0 {
        return failure_outcome(SPEC_ERR_STEP_SHAPE, pre_slot_count);
    }
    let body = match id.0.checked_add(1) {
        Some(value) => value,
        None => return failure_outcome(SPEC_ERR_LIMIT_EXCEEDED, pre_slot_count),
    };
    let advance_n = match body_len.checked_add(1) {
        Some(value) => value,
        None => return failure_outcome(SPEC_ERR_INDEX_RANGE, pre_slot_count),
    };
    let advance = match id.0.checked_add(advance_n) {
        Some(value) => value,
        None => return failure_outcome(SPEC_ERR_LIMIT_EXCEEDED, pre_slot_count),
    };
    let done_n = match body_len.checked_add(2) {
        Some(value) => value,
        None => return failure_outcome(SPEC_ERR_INDEX_RANGE, pre_slot_count),
    };
    let done = match id.0.checked_add(done_n) {
        Some(value) => value,
        None => return failure_outcome(SPEC_ERR_LIMIT_EXCEEDED, pre_slot_count),
    };
    let pre = pre_slot_count as u32;
    let post = pre + 3 + body_len as u32;
    if post > u16::MAX as u32 {
        return failure_outcome(SPEC_ERR_SLOT_RANGE, pre_slot_count);
    }
    SpecCollectIROutcome {
        ok: true,
        error_kind: SPEC_ERR_NONE,
        pre_slot_count,
        post_slot_count: post as u16,
        emitted_node_count: u32::from(body_node_count).saturating_add(3),
        collector_slot: (pre + 1) as u16,
        finish_slot: (pre + 2) as u16,
        start_step_id: id.0,
        start_source: source.0,
        start_limit: limit,
        start_page_size: page_size,
        start_body_id: body,
        start_done_id: done,
        body_first_step_id: body,
        body_last_step_id: (id.0 as u32 + body_len as u32) as u16,
        body_first_output_slot: (pre + 3) as u16,
        body_last_output_slot: (pre + 2 + body_len as u32) as u16,
        next_step_id: advance,
        next_collector_slot: (pre + 1) as u16,
        next_body_id: body,
        next_done_id: done,
        finish_step_id: done,
        finish_collector_slot: (pre + 1) as u16,
        node_0_kind: KIND_COLLECT_START,
        next_kind: KIND_COLLECT_NEXT,
        finish_kind: KIND_COLLECT_FINISH,
    }
}

}
