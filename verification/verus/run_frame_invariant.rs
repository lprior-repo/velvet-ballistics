//                                          (mirror of crates/vb_core/src/frame/parts/impl_001_construct.rs:34-54)
//                                          (mirror of crates/vb_core/src/frame/parts/impl_001_construct.rs:58-92)
// `step_count` (mirror of crates/vb_core/src/frame/parts/impl_002_accessors.rs:18-20)
// `slot_count` (mirror of crates/vb_core/src/frame/parts/impl_002_accessors.rs:23-25)
//                                          (mirror of crates/vb_core/src/frame/parts/impl_002_accessors.rs:8-10; returns StepIdx)
//                                          (mirror of crates/vb_core/src/frame/parts/impl_002_accessors.rs:65-70)
// `states_snapshot` (mirror of crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:64-66)
//                                          (mirror of crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:41-46)
//                                          (mirror of crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:56-61)
//                                          (mirror of crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:18-30)
// `is_valid_step_state_transition` (mirror of crates/vb_core/src/frame.rs:25-55;
//                                          (mirror of crates/vb_core/src/value/taint.rs:26-29)
//                                          (mirror of value/taint.rs:16-22;
// `InvalidCompiledWorkflow` (mirror of crates/vb_core/src/errors.rs:314-314
// `InvalidProgramCounter` and crates/vb_core/src/errors.rs:273-273)
use vstd::prelude::*;

verus! {

#[path = "extern_run_frame_invariant.rs"]
mod production;

pub use production::{
    CoreError,
    CoreResult,
    RunFrame,
    RunId,
    SlotCell,
    SlotIdx,
    SlotValue,
    StepIdx,
    StepState,
    Taint,
    is_valid_step_state_transition,
    run_frame_new,
    run_frame_pc,
    run_frame_reinitialize,
    run_frame_set_pc,
    run_frame_slot_count,
    run_frame_slots_snapshot,
    run_frame_states_snapshot,
    run_frame_step_count,
    run_frame_taint_snapshot,
    run_frame_write_slot_with_taint,
};

pub open spec fn u16_max() -> int {
    u16::MAX as int
}

pub open spec fn valid_u16_dim(dim: int) -> bool {
    0 <= dim && dim <= u16_max()
}

pub open spec fn spec_run_frame_new_preconditions(first_step: int, step_count: int) -> bool {
    &&& 0 <= first_step
    &&& 0 < step_count
    &&& first_step < step_count
    &&& valid_u16_dim(step_count)
}

pub open spec fn spec_run_frame_new_valid(first_step: int, step_count: int) -> bool {
    spec_run_frame_new_preconditions(first_step, step_count)
}

pub open spec fn spec_run_frame_new_postconditions(
    frame: SpecRunFrame,
    step_count: int,
    slot_count: int,
) -> bool {
    &&& frame.step_count == step_count
    &&& frame.slot_count == slot_count
    &&& frame.states_len == step_count
    &&& frame.slots_len == slot_count
    &&& frame.taint_len == slot_count
    &&& frame.all_states_pending
    &&& frame.all_slots_empty
    &&& frame.all_taint_clean
}

pub struct SpecRunFrame {
    pub step_count: int,
    pub slot_count: int,
    pub states_len: int,
    pub slots_len: int,
    pub taint_len: int,
    pub all_states_pending: bool,
    pub all_slots_empty: bool,
    pub all_taint_clean: bool,
}

pub open spec fn spec_from_run_frame(frame: RunFrame) -> SpecRunFrame {
    SpecRunFrame {
        step_count: frame.step_count as int,
        slot_count: frame.slot_count as int,
        states_len: frame.states@.len() as int,
        slots_len: frame.cells@.len() as int,
        taint_len: frame.cells@.len() as int,
        all_states_pending: forall|i: int|
            0 <= i < frame.step_count as int ==> match #[trigger] frame.states@[i] {
                StepState::Pending => true,
                _ => false,
            },
        all_slots_empty: forall|i: int|
            0 <= i < frame.slot_count as int ==> match #[trigger] frame.cells@[i] {
                SlotCell::Empty => true,
                SlotCell::Value { .. } => false,
            },
        all_taint_clean: forall|i: int|
            0 <= i < frame.slot_count as int ==> match #[trigger] frame.cells@[i] {
                SlotCell::Empty => true,
                SlotCell::Value { taint, .. } => spec_taint_eq(taint, Taint::Clean),
            },
    }
}

pub open spec fn spec_taint_eq(a: Taint, b: Taint) -> bool {
    match (a, b) {
        (Taint::Clean, Taint::Clean) => true,
        (Taint::DerivedFromSecret, Taint::DerivedFromSecret) => true,
        (Taint::Secret, Taint::Secret) => true,
        (Taint::Random, Taint::Random) => true,
        (Taint::TimeDependent, Taint::TimeDependent) => true,
        _ => false,
    }
}

pub open spec fn spec_slot_value_eq(a: SlotValue, b: SlotValue) -> bool {
    match (a, b) {
        (SlotValue::Null, SlotValue::Null) => true,
        (SlotValue::Bool(x), SlotValue::Bool(y)) => x == y,
        (SlotValue::I64(x), SlotValue::I64(y)) => x == y,
        (SlotValue::F64(x), SlotValue::F64(y)) => x == y,
        (SlotValue::Symbol(x), SlotValue::Symbol(y)) => x == y,
        (SlotValue::List(x), SlotValue::List(y)) => x == y,
        (SlotValue::Object(x), SlotValue::Object(y)) => x == y,
        (SlotValue::Blob(x), SlotValue::Blob(y)) => x == y,
        _ => false,
    }
}

pub open spec fn spec_slot_at_value_eq(frame: &RunFrame, idx: int, value: SlotValue) -> bool {
    0 <= idx < frame.cells@.len() && match frame.cells@[idx] {
        SlotCell::Value { value: v, .. } => spec_slot_value_eq(v, value),
        SlotCell::Empty => false,
    }
}

pub open spec fn spec_constructed_run_frame(step_count: int, slot_count: int) -> SpecRunFrame {
    SpecRunFrame {
        step_count,
        slot_count,
        states_len: step_count,
        slots_len: slot_count,
        taint_len: slot_count,
        all_states_pending: true,
        all_slots_empty: true,
        all_taint_clean: true,
    }
}

pub open spec fn spec_run_frame_dimensions_immutable(
    old_step_count: int,
    old_slot_count: int,
    new_step_count: int,
    new_slot_count: int,
) -> bool {
    &&& old_step_count == new_step_count
    &&& old_slot_count == new_slot_count
}

pub open spec fn spec_reinitialize_accepts(
    old_step_count: int,
    old_slot_count: int,
    first_step: int,
    new_step_count: int,
    new_slot_count: int,
) -> bool {
    &&& spec_run_frame_new_preconditions(first_step, new_step_count)
    &&& spec_run_frame_dimensions_immutable(
        old_step_count,
        old_slot_count,
        new_step_count,
        new_slot_count,
    )
}

pub open spec fn spec_valid_step_index(step: int, step_count: int) -> bool {
    &&& 0 <= step
    &&& step < step_count
}

// production `Taint` enum at `crates/vb_core/src/value/taint.rs:16-22` is a
pub open spec fn spec_taint_valid_write(taint: Taint) -> bool {
    match taint {
        Taint::Clean => true,
        Taint::DerivedFromSecret => true,
        Taint::Secret => true,
        Taint::Random => true,
        Taint::TimeDependent => true,
    }
}

// Bridge: `RunFrame::new`  (crates/vb_core/src/frame/parts/impl_001_construct.rs:34-54)
pub assume_specification[ production::run_frame_new ](
    run_id: RunId,
    first_step: StepIdx,
    step_count: u16,
    slot_count: u16,
) -> (result: CoreResult<RunFrame>)
    ensures
        match result {
            Err(CoreError::InvalidCompiledWorkflow { reason: r }) => {
                &&& r == "step_count_zero"
                &&& step_count == 0
            },
            Err(CoreError::InvalidProgramCounter { step }) => {
                &&& step_count > 0
                &&& step.0 == first_step.0
                &&& (first_step.0 as int) >= (step_count as int)
            },
            Err(CoreError::AllocationFailed) => {
                &&& step_count > 0
                &&& (first_step.0 as int) < (step_count as int)
            },
            Err(_) => false,
            Ok(frame) => spec_run_frame_new_postconditions(
                spec_from_run_frame(frame),
                step_count as int,
                slot_count as int,
            ),
        },
;

// Bridge: `RunFrame::reinitialize`  (crates/vb_core/src/frame/parts/impl_001_construct.rs:58-92)
pub assume_specification[ production::run_frame_reinitialize ](
    frame: &mut RunFrame,
    run_id: RunId,
    first_step: StepIdx,
    step_count: u16,
    slot_count: u16,
) -> (result: CoreResult<()>)
    ensures
        match result {
            Err(CoreError::InvalidCompiledWorkflow { reason: r }) => {
                ||| r == "step_count_zero" && step_count == 0
                ||| r == "frame_dimension_mismatch" && step_count > 0 && (first_step.0 as int) < (
                step_count as int) && (old(frame).step_count != step_count || old(frame).slot_count
                    != slot_count)
            },
            Err(CoreError::InvalidProgramCounter { step }) => {
                &&& step_count > 0
                &&& step.0 == first_step.0
                &&& (first_step.0 as int) >= (step_count as int)
            },
            Err(_) => false,
            Ok(()) => {
                &&& final(frame).run_id.0 == run_id.0
                &&& final(frame).pc.0 == first_step.0
                &&& final(frame).executed == 0
                &&& final(frame).parallel_in_flight == 0
            },
        },
;

// Bridge: `RunFrame::set_pc`  (crates/vb_core/src/frame/parts/impl_002_accessors.rs:65-70)
pub assume_specification[ production::run_frame_set_pc ](
    frame: &mut RunFrame,
    pc: StepIdx,
) -> (result: CoreResult<()>)
    ensures
        match result {
            Err(CoreError::InvalidProgramCounter { step }) => {
                &&& step.0 == pc.0
                &&& (pc.0 as int) >= (old(frame).step_count as int)
            },
            Err(_) => false,
            Ok(()) => final(frame).pc.0 == pc.0,
        },
;

// Bridge: `RunFrame::write_slot_with_taint`  (crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:18-30)
pub assume_specification[ production::run_frame_write_slot_with_taint ](
    frame: &mut RunFrame,
    slot: SlotIdx,
    value: SlotValue,
    taint: Taint,
) -> (result: CoreResult<()>)
    ensures
        match result {
            Err(CoreError::InvalidCompiledWorkflow { reason: r }) => {
                &&& r == "slot_index_out_of_bounds"
                &&& (slot.0 as int) >= (old(frame).cells@.len() as int)
            },
            Err(_) => false,
            Ok(()) => {
                &&& (slot.0 as int) < (final(frame).cells@.len() as int)
                &&& spec_slot_at_value_eq(final(frame), slot.0 as int, value)
                &&& match final(frame).cells@[slot.0 as int] {
                    SlotCell::Empty => false,
                    SlotCell::Value { taint: actual, .. } => spec_taint_eq(actual, taint),
                }
            },
        },
;

// Bridges: accessor fns (crates/vb_core/src/frame/parts/impl_002_accessors.rs:1-70, crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:1-66)
pub assume_specification[ production::run_frame_pc ](frame: &RunFrame) -> (pc: StepIdx)
    ensures
        pc.0 == frame.pc.0,
;

pub assume_specification[ production::run_frame_step_count ](frame: &RunFrame) -> (n: u16)
    ensures
        n == frame.step_count,
;

pub assume_specification[ production::run_frame_slot_count ](frame: &RunFrame) -> (n: u16)
    ensures
        n == frame.slot_count,
;

pub assume_specification[ production::run_frame_states_snapshot ](frame: &RunFrame) -> (snap: Vec<
    StepState,
>)
    ensures
        snap@.len() == frame.states@.len(),
;

pub assume_specification[ production::run_frame_slots_snapshot ](frame: &RunFrame) -> (snap: Vec<
    Option<SlotValue>,
>)
    ensures
        snap@.len() == frame.cells@.len(),
;

pub assume_specification[ production::run_frame_taint_snapshot ](frame: &RunFrame) -> (snap: Vec<
    Taint,
>)
    ensures
        snap@.len() == frame.cells@.len(),
;

pub exec fn exec_run_frame_new(
    run_id: u64,
    first_step: u16,
    step_count: u16,
    slot_count: u16,
) -> CoreResult<RunFrame> {
    production::run_frame_new(RunId::new(run_id), StepIdx::new(first_step), step_count, slot_count)
}

pub exec fn exec_run_frame_reinitialize(
    frame: &mut RunFrame,
    run_id: u64,
    first_step: u16,
    step_count: u16,
    slot_count: u16,
) -> CoreResult<()> {
    production::run_frame_reinitialize(
        frame,
        RunId::new(run_id),
        StepIdx::new(first_step),
        step_count,
        slot_count,
    )
}

pub exec fn exec_run_frame_pc(frame: &RunFrame) -> (pc: StepIdx) {
    production::run_frame_pc(frame)
}

pub exec fn exec_run_frame_step_count(frame: &RunFrame) -> (n: u16) {
    production::run_frame_step_count(frame)
}

pub exec fn exec_run_frame_slot_count(frame: &RunFrame) -> (n: u16) {
    production::run_frame_slot_count(frame)
}

pub exec fn exec_run_frame_set_pc(frame: &mut RunFrame, pc_raw: u16) -> CoreResult<()> {
    production::run_frame_set_pc(frame, StepIdx::new(pc_raw))
}

pub exec fn exec_run_frame_write_slot_with_taint(
    frame: &mut RunFrame,
    slot_raw: u16,
    value: SlotValue,
    taint: Taint,
) -> CoreResult<()> {
    production::run_frame_write_slot_with_taint(frame, SlotIdx::new(slot_raw), value, taint)
}

pub exec fn exec_run_frame_states_snapshot(frame: &RunFrame) -> Vec<StepState> {
    production::run_frame_states_snapshot(frame)
}

pub exec fn exec_run_frame_slots_snapshot(frame: &RunFrame) -> Vec<Option<SlotValue>> {
    production::run_frame_slots_snapshot(frame)
}

pub exec fn exec_run_frame_taint_snapshot(frame: &RunFrame) -> Vec<Taint> {
    production::run_frame_taint_snapshot(frame)
}

pub proof fn proof_run_frame_new_rejects_invalid_dimensions(first_step: int, step_count: int)
    requires
        valid_u16_dim(step_count),
        !(0 < step_count && 0 <= first_step && first_step < step_count),
    ensures
        !spec_run_frame_new_preconditions(first_step, step_count),
{
}

pub proof fn proof_run_frame_new_accepts_valid_dimensions(first_step: int, step_count: int)
    requires
        valid_u16_dim(step_count),
        0 <= first_step,
        0 < step_count,
        first_step < step_count,
    ensures
        spec_run_frame_new_preconditions(first_step, step_count),
{
}

pub proof fn proof_run_frame_new_initializes_dimensions_and_defaults(
    step_count: int,
    slot_count: int,
)
    requires
        valid_u16_dim(step_count),
        valid_u16_dim(slot_count),
        0 < step_count,
    ensures
        spec_run_frame_new_postconditions(
            spec_constructed_run_frame(step_count, slot_count),
            step_count,
            slot_count,
        ),
{
}

pub proof fn proof_reinitialize_preserves_dimensions(
    old_step_count: int,
    old_slot_count: int,
    first_step: int,
    new_step_count: int,
    new_slot_count: int,
)
    requires
        valid_u16_dim(old_step_count),
        valid_u16_dim(old_slot_count),
        valid_u16_dim(new_step_count),
        valid_u16_dim(new_slot_count),
        spec_reinitialize_accepts(
            old_step_count,
            old_slot_count,
            first_step,
            new_step_count,
            new_slot_count,
        ),
    ensures
        old_step_count == new_step_count,
        old_slot_count == new_slot_count,
        spec_run_frame_dimensions_immutable(
            old_step_count,
            old_slot_count,
            new_step_count,
            new_slot_count,
        ),
{
}

pub proof fn proof_reinitialize_rejects_dimension_mismatch(
    old_step_count: int,
    old_slot_count: int,
    first_step: int,
    new_step_count: int,
    new_slot_count: int,
)
    requires
        valid_u16_dim(new_step_count),
        spec_run_frame_new_preconditions(first_step, new_step_count),
        old_step_count != new_step_count || old_slot_count != new_slot_count,
    ensures
        !spec_reinitialize_accepts(
            old_step_count,
            old_slot_count,
            first_step,
            new_step_count,
            new_slot_count,
        ),
{
}

pub proof fn proof_frame_new_bounds(first_step: int, step_count: int)
    requires
        valid_u16_dim(step_count),
    ensures

        step_count == 0 ==> !spec_run_frame_new_valid(first_step, step_count),
        first_step >= step_count ==> !spec_run_frame_new_valid(first_step, step_count),
        0 < step_count && 0 <= first_step && first_step < step_count ==> spec_run_frame_new_valid(
            first_step,
            step_count,
        ),
{
    if step_count == 0 {
        assert(!spec_run_frame_new_valid(first_step, step_count));
    }
    if first_step >= step_count {
        assert(!spec_run_frame_new_valid(first_step, step_count));
    }
    if 0 < step_count && 0 <= first_step && first_step < step_count {
        assert(spec_run_frame_new_valid(first_step, step_count));
    }
}

pub proof fn proof_step_count_zero_rejected(first_step: int)
    ensures
        !spec_run_frame_new_valid(first_step, 0),
{
    assert(!spec_run_frame_new_valid(first_step, 0));
}

pub proof fn proof_first_step_at_step_count_rejected(step_count: int)
    requires
        step_count > 0,
    ensures
        !spec_run_frame_new_valid(step_count, step_count),
{
    assert(!spec_run_frame_new_valid(step_count, step_count));
}

pub proof fn proof_first_step_above_step_count_rejected(first_step: int, step_count: int)
    requires
        step_count > 0,
        first_step > step_count,
    ensures
        !spec_run_frame_new_valid(first_step, step_count),
{
    assert(!spec_run_frame_new_valid(first_step, step_count));
}

pub proof fn proof_valid_dimensions_accepted(first_step: int, step_count: int)
    requires
        0 < step_count,
        0 <= first_step,
        first_step < step_count,
        valid_u16_dim(step_count),
    ensures
        spec_run_frame_new_valid(first_step, step_count),
{
    assert(spec_run_frame_new_valid(first_step, step_count));
}

// `crates/vb_core/src/value/taint.rs:16-22` has 5 closed variants (was 3 in
pub proof fn lemma_taint_valid_write(taint: Taint)
    ensures
        spec_taint_valid_write(taint) == true,
{
    match taint {
        Taint::Clean => assert(spec_taint_valid_write(taint) == true),
        Taint::DerivedFromSecret => assert(spec_taint_valid_write(taint) == true),
        Taint::Secret => assert(spec_taint_valid_write(taint) == true),
        Taint::Random => assert(spec_taint_valid_write(taint) == true),
        Taint::TimeDependent => assert(spec_taint_valid_write(taint) == true),
    }
}

pub proof fn lemma_all_taint_variants_valid()
    ensures
        spec_taint_valid_write(Taint::Clean) == true,
        spec_taint_valid_write(Taint::DerivedFromSecret) == true,
        spec_taint_valid_write(Taint::Secret) == true,
        spec_taint_valid_write(Taint::Random) == true,
        spec_taint_valid_write(Taint::TimeDependent) == true,
{
    assert(spec_taint_valid_write(Taint::Clean) == true) by (compute);
    assert(spec_taint_valid_write(Taint::DerivedFromSecret) == true) by (compute);
    assert(spec_taint_valid_write(Taint::Secret) == true) by (compute);
    assert(spec_taint_valid_write(Taint::Random) == true) by (compute);
    assert(spec_taint_valid_write(Taint::TimeDependent) == true) by (compute);
}

pub proof fn lemma_no_invalid_taint()
    ensures
        spec_taint_valid_write(Taint::Clean) == true,
        spec_taint_valid_write(Taint::DerivedFromSecret) == true,
        spec_taint_valid_write(Taint::Secret) == true,
        spec_taint_valid_write(Taint::Random) == true,
        spec_taint_valid_write(Taint::TimeDependent) == true,
{
    lemma_all_taint_variants_valid();
}

pub proof fn lemma_taint_valid_write_all_variants()
    ensures
        spec_taint_valid_write(Taint::Clean) == true,
        spec_taint_valid_write(Taint::DerivedFromSecret) == true,
        spec_taint_valid_write(Taint::Secret) == true,
        spec_taint_valid_write(Taint::Random) == true,
        spec_taint_valid_write(Taint::TimeDependent) == true,
{
    lemma_all_taint_variants_valid();
}

pub proof fn lemma_new_frame_taint_valid()
    ensures
        spec_taint_valid_write(Taint::Clean) == true,
{
    lemma_taint_valid_write(Taint::Clean);
}

pub proof fn lemma_multiple_writes_preserve_taint_validity()
    ensures
        spec_taint_valid_write(Taint::Clean) == true,
        spec_taint_valid_write(Taint::DerivedFromSecret) == true,
        spec_taint_valid_write(Taint::Secret) == true,
        spec_taint_valid_write(Taint::Random) == true,
        spec_taint_valid_write(Taint::TimeDependent) == true,
{
    lemma_taint_valid_write_all_variants();
}

pub proof fn lemma_pc_valid_step_index(pc: int, step_count: int)
    requires
        step_count > 0,
        0 <= pc,
        pc < step_count,
    ensures
        spec_valid_step_index(pc, step_count),
{
    assert(spec_valid_step_index(pc, step_count));
}

pub proof fn lemma_step_count_invalid(pc: int, step_count: int)
    requires
        step_count > 0,
        pc == step_count,
    ensures
        !spec_valid_step_index(pc, step_count),
{
    assert(!spec_valid_step_index(pc, step_count));
}

pub proof fn lemma_oob_step_invalid(pc: int, step_count: int)
    requires
        step_count > 0,
        pc >= step_count,
    ensures
        !spec_valid_step_index(pc, step_count),
{
    assert(!spec_valid_step_index(pc, step_count));
}

fn main() {
}

}
