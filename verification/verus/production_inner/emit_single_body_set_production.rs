// `crates/vb_compile/src/mod_compile_lowering/part_04.rs:101-145`.
// Production decision shape (from `crates/vb_compile/src/mod_compile_lowering/part_04.rs:101-145`):
//     (`crates/vb_compile/src/mod_compile_lowering/part_04.rs:101-109`)
//     -> Ok(()) (`crates/vb_compile/src/mod_compile_lowering/part_04.rs:125-131`)
//     -> `lower_do_body_set(...)` (`crates/vb_compile/src/mod_compile_lowering/part_04.rs:132-134`; parse errors are not part of the
//     (`crates/vb_compile/src/mod_compile_lowering/part_04.rs:135-145`)
//      `crates/vb_compile/src/mod_compile_errors/kind.rs:124-125` and
//      `CompileError::UnsupportedStepPrimitive` at crates/vb_compile/src/mod_compile_errors/kind.rs:118-119
//   2. Production `body: &[crate::StepAst]` is at `crates/vb_compile/src/mod_compile_lowering/part_04.rs:102`;
//      its length check is at `crates/vb_compile/src/mod_compile_lowering/part_04.rs:110-115`.
// DRIFT POLICY: This file MUST be regenerated from
// `crates/vb_compile/src/mod_compile_lowering/part_04.rs:101-145`
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

// `crates/vb_core/src/ids/mod.rs:49` (numeric_id! invocation; macro at `crates/vb_core/src/ids/mod.rs:7-35`). The mirror exposes the inner
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct StepIdx(pub u16);

impl StepIdx {
    // `crates/vb_core/src/ids/mod.rs:17-19` (numeric_id! macro body).
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    // `crates/vb_core/src/ids/mod.rs:22-24` (numeric_id! macro body).
    pub const fn get(self) -> u16 {
        self.0
    }

    // `crates/vb_core/src/ids/mod.rs:41-43` (`checked_index!` macro body; invoked for StepIdx at `crates/vb_core/src/ids/mod.rs:64`).
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

// `crates/vb_core/src/ids/mod.rs:50` (numeric_id! invocation).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SlotIdx(pub u16);

impl SlotIdx {
    // `crates/vb_core/src/ids/mod.rs:17-19` (numeric_id! macro body).
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    // `crates/vb_core/src/ids/mod.rs:22-24` (numeric_id! macro body).
    pub const fn get(self) -> u16 {
        self.0
    }
}

// `crates/vb_compile/src/mod_compile_lowering/part_05_digest.rs:96-108`.
// Production: `StepPrimitive::Set { .. }` (part_05_digest.rs:106-127)
pub const PRIMITIVE_SET_TAG: u8 = 0;

// Production: `StepPrimitive::Do { .. }` (part_05_digest.rs:106-127)
pub const PRIMITIVE_DO_TAG: u8 = 1;

// Production: `StepPrimitive::Save { .. }` (part_05_digest.rs:106-127)
pub const PRIMITIVE_SAVE_TAG: u8 = 2;

// Production: `StepPrimitive::Choose { .. }` (part_05_digest.rs:106-127)
pub const PRIMITIVE_CHOOSE_TAG: u8 = 3;

// Production: `StepPrimitive::ForEach { .. }` (part_05_digest.rs:106-127)
pub const PRIMITIVE_FOR_EACH_TAG: u8 = 4;

// Production: `StepPrimitive::Together { .. }` (part_05_digest.rs:106-127)
pub const PRIMITIVE_TOGETHER_TAG: u8 = 5;

// Production: `StepPrimitive::Collect { .. }` (part_05_digest.rs:106-127)
pub const PRIMITIVE_COLLECT_TAG: u8 = 6;

// Production: `StepPrimitive::Aggregate { .. }` (part_05_digest.rs:106-127)
pub const PRIMITIVE_AGGREGATE_TAG: u8 = 7;

// Production: `StepPrimitive::Repeat { .. }` (part_05_digest.rs:106-127)
pub const PRIMITIVE_REPEAT_TAG: u8 = 8;

// Production: `StepPrimitive::Wait { .. }` (part_05_digest.rs:106-127)
pub const PRIMITIVE_WAIT_TAG: u8 = 9;

// Production: `StepPrimitive::Ask { .. }` (part_05_digest.rs:106-127)
pub const PRIMITIVE_ASK_TAG: u8 = 10;

// Production: `StepPrimitive::Finish { .. }` (part_05_digest.rs:106-127)
pub const PRIMITIVE_FINISH_TAG: u8 = 11;

//   - `CompileError::StepFieldShape` at crates/vb_compile/src/mod_compile_errors/kind.rs:124-125
//   - `CompileError::UnsupportedStepPrimitive` at crates/vb_compile/src/mod_compile_errors/kind.rs:118-119
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SpecCompileError {
    // Mirror of `CompileError::StepFieldShape` at crates/vb_compile/src/mod_compile_errors/kind.rs:124-125.
    StepFieldShape {
        step: u64,
        field: u8,
        expected: u8,
    },
    // crates/vb_compile/src/mod_compile_errors/kind.rs:118-119.
    UnsupportedStepPrimitive {
        step: u64,
        primitive: u8,
    },
}

// `field` tag for literal `"steps"` is produced at `crates/vb_compile/src/mod_compile_lowering/part_04.rs:111-123`.
pub const FIELD_STEPS: u8 = 0;

// `crates/vb_compile/src/mod_compile_lowering/part_04.rs:110-115`).
pub const EXPECTED_EXACTLY_ONE_SET_STEP: u8 = 0;

// `crates/vb_compile/src/mod_compile_lowering/part_04.rs:117-123`). Reserved for the unreachable
pub const EXPECTED_ONE_SET_STEP: u8 = 1;

// `crates/vb_compile/src/mod_compile_lowering/part_04.rs:96-177`.
#[verifier::external]
pub fn emit_single_body_set_projection(
    body_len: usize,
    primitive_tag: u8,
    diagnostic_step: usize,
) -> (result: Result<(), SpecCompileError>) {
    if body_len != 1 {
        Err(
            SpecCompileError::StepFieldShape {
                step: diagnostic_step as u64,
                field: FIELD_STEPS,
                expected: EXPECTED_EXACTLY_ONE_SET_STEP,
            },
        )
    } else if primitive_tag == PRIMITIVE_SET_TAG || primitive_tag == PRIMITIVE_DO_TAG {
        Ok(())
    } else {
        Err(
            SpecCompileError::UnsupportedStepPrimitive {
                step: diagnostic_step as u64,
                primitive: primitive_tag,
            },
        )
    }
}

}
