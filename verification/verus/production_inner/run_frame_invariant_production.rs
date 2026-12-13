//      `use crate::value::{SlotCell, SlotValue, Taint}` in `crates/vb_core/src/frame.rs:5` are not
// DRIFT POLICY: Review this mirror whenever the source ranges below
// `crates/vb_core/src/frame.rs:58-68`
// Production `crates/vb_core/src/frame.rs:58-68`
// Production `crates/vb_core/src/value/taint.rs:16-22`
// Production `crates/vb_core/src/value/taint.rs:26-29`
// Production `crates/vb_core/src/frame/parts/impl_001_construct.rs:1-31`
// Production `crates/vb_core/src/frame/parts/impl_001_construct.rs:34-54`
// Production `crates/vb_core/src/frame/parts/impl_001_construct.rs:58-92`
// Production `crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:18-30`
// Production `crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:41-46`
// Production `crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:56-61`
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

// Mirror of `RunId` (u64 newtype) at `crates/vb_core/src/ids/mod.rs:59`.
#[derive(Clone, Copy)]
pub struct RunId(pub u64);

impl RunId {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

// Mirror of `StepIdx` (u16 newtype) at `crates/vb_core/src/ids/mod.rs:49`.
#[derive(Clone, Copy)]
pub struct StepIdx(pub u16);

impl StepIdx {
    pub const ZERO: Self = Self(0);

    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }

    #[must_use]
    pub fn as_usize(self) -> usize {
        usize::from(self.0)
    }
}

// Mirror of `SlotIdx` (u16 newtype) at `crates/vb_core/src/ids/mod.rs:50`.
#[derive(Clone, Copy)]
pub struct SlotIdx(pub u16);

impl SlotIdx {
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }

    #[must_use]
    pub fn as_usize(self) -> usize {
        usize::from(self.0)
    }
}

// Mirror of the `Taint` discriminant set at `crates/vb_core/src/value/taint.rs:16-22`.
#[derive(Clone, Copy)]
pub enum Taint {
    Clean = 0,
    DerivedFromSecret = 1,
    Secret = 2,
    Random = 3,
    TimeDependent = 4,
}

// Mirror of `SlotValue` at `crates/vb_core/src/value/slot.rs:13-22`. The
#[derive(Clone, Copy)]
pub enum SlotValue {
    Null,
    Bool(bool),
    I64(i64),
    F64(i64),
    Symbol(u32),
    List(u32),
    Object(u32),
    Blob(u64),
}

#[derive(Clone, Copy)]
pub enum SlotCell {
    Empty,
    Value { value: SlotValue, taint: Taint },
}

// (`crates/vb_core/src/errors.rs:102-104`); the mirror mirrors only the
#[derive(Clone)]
pub enum CoreError {
    InvalidCompiledWorkflow { reason: &'static str },
    InvalidProgramCounter { step: StepIdx },
    SlotOutOfBounds { slot: SlotIdx },
    AllocationFailed,
}

// at `crates/vb_core/src/errors.rs:14`.
pub type CoreResult<T> = Result<T, CoreError>;

// StepState — mirror of `crates/vb_core/src/frame.rs:10-19`
// `crates/vb_core/src/frame.rs:10-19`. The 8 variants are the exact set
#[derive(Clone, Copy)]
pub enum StepState {
    Pending,
    Running,
    Succeeded,
    Failed,
    Skipped,
    Waiting,
    Asking,
    Cancelled,
}

// RunFrame — mirror of `crates/vb_core/src/frame.rs:58-68`
pub struct RunFrame {
    pub run_id: RunId,
    pub pc: StepIdx,
    pub executed: u64,
    pub step_count: u16,
    pub slot_count: u16,
    pub max_parallel_in_flight: u16,
    pub parallel_in_flight: u16,
    pub states: Box<[StepState]>,
    pub cells: Box<[SlotCell]>,
}

// `crates/vb_core/src/frame/parts/impl_001_construct.rs:34-54`.
#[verifier::external]
pub fn run_frame_new(
    run_id: RunId,
    first_step: StepIdx,
    step_count: u16,
    slot_count: u16,
) -> CoreResult<RunFrame> {
    let states_len = usize::from(step_count);
    if states_len == 0 {
        return Err(CoreError::InvalidCompiledWorkflow { reason: "step_count_zero" });
    }
    if first_step.as_usize() >= states_len {
        return Err(CoreError::InvalidProgramCounter { step: first_step });
    }
    let slots_len = usize::from(slot_count);
    type FrameArrays = (Box<[StepState]>, Box<[SlotCell]>);
    fn try_frame_array<T>(len: usize, make: impl FnMut() -> T) -> CoreResult<Box<[T]>> {
        let mut values = Vec::new();
        values.try_reserve_exact(len).map_err(|_error| CoreError::AllocationFailed)?;
        if core::mem::size_of::<T>() != 0 && values.capacity() != len {
            return Err(CoreError::AllocationFailed);
        }
        values.resize_with(len, make);
        Ok(values.into_boxed_slice())
    }
    fn frame_arrays(states_len: usize, slots_len: usize) -> CoreResult<FrameArrays> {
        let states = try_frame_array(states_len, || StepState::Pending)?;
        let cells = try_frame_array(slots_len, || SlotCell::Empty)?;
        Ok((states, cells))
    }
    let (states, cells) = frame_arrays(states_len, slots_len)?;
    Ok(
        RunFrame {
            run_id,
            pc: first_step,
            executed: 0,
            step_count,
            slot_count,
            max_parallel_in_flight: u16::MAX,
            parallel_in_flight: 0,
            states,
            cells,
        },
    )
}

// `crates/vb_core/src/frame/parts/impl_001_construct.rs:58-92`.
#[verifier::external]
pub fn run_frame_reinitialize(
    frame: &mut RunFrame,
    run_id: RunId,
    first_step: StepIdx,
    step_count: u16,
    slot_count: u16,
) -> CoreResult<()> {
    let states_len = usize::from(step_count);
    if states_len == 0 {
        return Err(CoreError::InvalidCompiledWorkflow { reason: "step_count_zero" });
    }
    if first_step.as_usize() >= states_len {
        return Err(CoreError::InvalidProgramCounter { step: first_step });
    }
    if frame.step_count != step_count || frame.slot_count != slot_count {
        return Err(CoreError::InvalidCompiledWorkflow { reason: "frame_dimension_mismatch" });
    }
    frame.run_id = run_id;
    frame.pc = first_step;
    frame.executed = 0;
    frame.max_parallel_in_flight = u16::MAX;
    frame.parallel_in_flight = 0;
    for state in frame.states.iter_mut() {
        *state = StepState::Pending;
    }
    for cell in frame.cells.iter_mut() {
        *cell = SlotCell::Empty;
    }
    Ok(())
}

// `crates/vb_core/src/frame/parts/impl_002_accessors.rs:18-20`.
#[verifier::external]
pub fn run_frame_step_count(frame: &RunFrame) -> u16 {
    frame.step_count
}

// `crates/vb_core/src/frame/parts/impl_002_accessors.rs:23-25`.
#[verifier::external]
pub fn run_frame_slot_count(frame: &RunFrame) -> u16 {
    frame.slot_count
}

// `crates/vb_core/src/frame/parts/impl_002_accessors.rs:8-10`.
#[verifier::external]
pub fn run_frame_pc(frame: &RunFrame) -> StepIdx {
    frame.pc
}

// `crates/vb_core/src/frame/parts/impl_002_accessors.rs:65-71`.
#[verifier::external]
pub fn run_frame_set_pc(frame: &mut RunFrame, pc: StepIdx) -> CoreResult<()> {
    if pc.as_usize() >= usize::from(frame.step_count) {
        return Err(CoreError::InvalidProgramCounter { step: pc });
    }
    frame.pc = pc;
    Ok(())
}

// `crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:18-30`.
#[verifier::external]
pub fn run_frame_write_slot_with_taint(
    frame: &mut RunFrame,
    slot: SlotIdx,
    value: SlotValue,
    taint: Taint,
) -> CoreResult<()> {
    let index = slot.as_usize();
    let cell = frame.cells.get_mut(index).ok_or(CoreError::SlotOutOfBounds { slot }).map_err(
        |error|
            match error {
                CoreError::SlotOutOfBounds { .. } => CoreError::InvalidCompiledWorkflow {
                    reason: "slot_index_out_of_bounds",
                },
                other => other,
            },
    )?;
    *cell = SlotCell::Value { value, taint };
    Ok(())
}

// `crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:64-66`.
#[verifier::external]
pub fn run_frame_states_snapshot(frame: &RunFrame) -> Vec<StepState> {
    frame.states.to_vec()
}

// `crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:41-46`.
#[verifier::external]
pub fn run_frame_slots_snapshot(frame: &RunFrame) -> Vec<Option<SlotValue>> {
    frame.cells.iter().map(
        |cell|
            match cell {
                SlotCell::Empty => None,
                SlotCell::Value { value, .. } => Some(*value),
            },
    ).collect()
}

// `crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:56-61`.
#[verifier::external]
pub fn run_frame_taint_snapshot(frame: &RunFrame) -> Vec<Taint> {
    frame.cells.iter().map(
        |cell|
            match cell {
                SlotCell::Empty => Taint::Clean,
                SlotCell::Value { taint, .. } => *taint,
            },
    ).collect()
}

// `crates/vb_core/src/frame.rs:25-55`. Pure decision fn (no Result).
// `crates/vb_core/src/frame.rs:25-55`; correspondence requires review.
#[verifier::external]
pub fn is_valid_step_state_transition(current: StepState, new: StepState) -> bool {
    if step_state_eq(current, new) {
        return true;
    }
    // `crates/vb_core/src/frame.rs:29-48`. Drift between this list and

    step_state_eq(current, StepState::Pending) && step_state_eq(new, StepState::Running)
        || step_state_eq(current, StepState::Pending) && step_state_eq(new, StepState::Succeeded)
        || step_state_eq(current, StepState::Pending) && step_state_eq(new, StepState::Failed)
        || step_state_eq(current, StepState::Pending) && step_state_eq(new, StepState::Cancelled)
        || step_state_eq(current, StepState::Pending) && step_state_eq(new, StepState::Skipped)
        || step_state_eq(current, StepState::Running) && step_state_eq(new, StepState::Succeeded)
        || step_state_eq(current, StepState::Running) && step_state_eq(new, StepState::Failed)
        || step_state_eq(current, StepState::Running) && step_state_eq(new, StepState::Waiting)
        || step_state_eq(current, StepState::Running) && step_state_eq(new, StepState::Asking)
        || step_state_eq(current, StepState::Running) && step_state_eq(new, StepState::Cancelled)
        || step_state_eq(current, StepState::Running) && step_state_eq(new, StepState::Skipped)
        || step_state_eq(current, StepState::Waiting) && step_state_eq(new, StepState::Running)
        || step_state_eq(current, StepState::Asking) && step_state_eq(new, StepState::Running)
        || step_state_eq(current, StepState::Succeeded) && step_state_eq(new, StepState::Succeeded)
        || step_state_eq(current, StepState::Succeeded) && step_state_eq(new, StepState::Pending)
        || step_state_eq(current, StepState::Failed) && step_state_eq(new, StepState::Failed)
        || step_state_eq(current, StepState::Cancelled) && step_state_eq(new, StepState::Cancelled)
        || step_state_eq(current, StepState::Skipped) && step_state_eq(new, StepState::Skipped)
}

pub fn step_state_eq(a: StepState, b: StepState) -> bool {
    matches!(
        (a, b),
        (StepState::Pending, StepState::Pending)
            | (StepState::Running, StepState::Running)
            | (StepState::Succeeded, StepState::Succeeded)
            | (StepState::Failed, StepState::Failed)
            | (StepState::Skipped, StepState::Skipped)
            | (StepState::Waiting, StepState::Waiting)
            | (StepState::Asking, StepState::Asking)
            | (StepState::Cancelled, StepState::Cancelled)
    )
}

}
