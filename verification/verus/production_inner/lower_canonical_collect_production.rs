// is `crates/vb_compile/src/mod_compile_lowering/bounded_collect.rs:225-242`
// DRIFT POLICY: This mirror MUST be regenerated from
// `crates/vb_compile/src/mod_compile_lowering/bounded_collect.rs:225-242`
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]
#![allow(unused_imports)]

use vstd::prelude::*;

verus! {

// `crates/vb_core/src/ids/mod.rs:49`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct StepIdx(pub u16);

impl StepIdx {
    // `crates/vb_core/src/ids/mod.rs:17-19`.
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    // `crates/vb_core/src/ids/mod.rs:22-24`.
    pub const fn get(self) -> u16 {
        self.0
    }

    // `crates/vb_core/src/ids/mod.rs:41-43`.
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }

    // `crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:159-164`.
    pub const fn checked_add(self, n: u16) -> Option<Self> {
        match self.0.checked_add(n) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }
}

// `crates/vb_core/src/ids/mod.rs:50`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SlotIdx(pub u16);

impl SlotIdx {
    // `crates/vb_core/src/ids/mod.rs:41-43`.
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    // `crates/vb_core/src/ids/mod.rs:22-24`.
    pub const fn get(self) -> u16 {
        self.0
    }

    // `crates/vb_core/src/ids/mod.rs:50`.
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

}
