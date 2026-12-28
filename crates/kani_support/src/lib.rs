//! Verification-only substitutes for Kani issue #5101.
#![cfg(kani)]

use std::hash::RandomState;

const _: () = assert!(size_of::<[u64; 2]>() == size_of::<RandomState>());

pub fn fixed_random_state() -> RandomState {
    // SAFETY: the pinned Kani sysroot stores two u64 keys, both accepting
    // every bit pattern. Recheck the private layout on toolchain upgrades.
    unsafe { std::mem::transmute::<[u64; 2], RandomState>([0, 1]) }
}
