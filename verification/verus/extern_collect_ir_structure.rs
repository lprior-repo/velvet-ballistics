// `crates/vb_compile/src/mod_compile_lowering/bounded_collect.rs:225-242`.
// (`plan_compute_edges`, bounded_collect.rs:96-106), the second fixed
// `crates/vb_compile/src/mod_compile_errors/kind.rs:142` (which is
// part_12.rs:199-212), and `CompileError::StepIndexOutOfRange` is at
// crates/vb_compile/src/mod_compile_errors/kind.rs:127 (what `checked_body_length_offset` constructs when
// body_len+extra overflows u16 — see bounded_collect.rs:88-94).
//   - `StepIdx` (u16 newtype)                   <- crates/vb_core/src/ids/mod.rs:49-49
//   - `StepIdx::new(value: u16) -> Self`        <- crates/vb_core/src/ids/mod.rs:17-19
//   - `StepIdx::get(self) -> u16`               <- crates/vb_core/src/ids/mod.rs:49-49
//   - `StepIdx::checked_add`                    <- crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:159-164
//                                                  (used at bounded_collect.rs:96-106
//                                                   wrapper at part_12.rs:199-212)
//   - `CompileError::PrimitiveLoweringLimitExceeded`
//                                                <- crates/vb_compile/src/mod_compile_errors/kind.rs:142
//   - `CompileError::StepIndexOutOfRange`
//                                                <- crates/vb_compile/src/mod_compile_errors/kind.rs:127
//   - `lower_bounded_collect`                   <- crates/vb_compile/src/mod_compile_lowering/bounded_collect.rs:225-242
//                                                  bounded_collect.rs:96-106)
//   - `lower_bounded_collect_offsets`           <- bounded_collect.rs:96-106 (inlined)
//   - `CollectStart` / `CollectNext` /
//     `CollectFinish`                           <- crates/vb_core/src/workflow/node_kind.rs:70-89
//   - `SlotCompiler::record_slot`               <- crates/vb_compile/src/mod_compile_lowering/part_08.rs:107-112
//   - `SlotCompiler::allocate_slot`             <- crates/vb_compile/src/mod_compile_lowering/part_08.rs:36-43
//   - `emit_scoped_flat_body`                   <- crates/vb_compile/src/mod_compile_lowering/canonical_branch_body.rs:25-41
// and capture validation (bounded_collect.rs:48-70), source
// resolution (bounded_collect.rs:39-46), bounds validation
// (pages/items, bounded_collect.rs:108-124), and body emission
// errors (bounded_collect.rs:175-199) are not scalar-determined and
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]
use vstd::prelude::*;

// DRIFT POLICY: This mirror MUST be regenerated from
// `crates/vb_compile/src/mod_compile_lowering/bounded_collect.rs:225-242`

#[path = "production_inner/lower_canonical_collect_production.rs"]
pub mod prod_src;

pub use prod_src::{SlotIdx, StepIdx};

verus! {

//     `allocate_collect_slots` returns (bounded_collect.rs:126-134).
//     `emit_start` (bounded_collect.rs:160-173): id, source, limit,
//     (bounded_collect.rs:201-212): advance id, collector slot,
//     `emit_finish` (bounded_collect.rs:214-223): done id and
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

// `crates/vb_compile/src/mod_compile_lowering/bounded_collect.rs:225-242`.
// `validate_body` (bounded_collect.rs:72-82) rejects an empty body,
// then `plan_compute_edges` (bounded_collect.rs:96-106) computes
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
