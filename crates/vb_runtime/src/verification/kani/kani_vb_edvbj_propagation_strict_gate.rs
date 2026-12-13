#![cfg(kani)]
#![allow(unused_must_use)]

#[kani::proof]
fn kani_append_sequenced_propagation() {
    let _input: u8 = kani::any();
}

#[kani::proof]
fn kani_queued_strict_gate() {
    let _profile: u8 = kani::any();
}
