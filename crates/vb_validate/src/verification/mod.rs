#![forbid(unsafe_code)]

#[cfg(kani)]
pub mod kani_idempotency_contract;

#[cfg(kani)]
pub mod kani_gate_08_accessor;

#[cfg(kani)]
pub mod kani_gate_08_structural;

#[cfg(kani)]
pub mod kani_step_primitives;

#[cfg(kani)]
pub mod gate_08_verus_proof;

#[cfg(kani)]
mod kani_gate_08_single;

#[cfg(kani)]
mod kani_schema;

#[cfg(kani)]
mod kani_capability;

#[cfg(kani)]
mod gate_07_stack;

#[cfg(kani)]
mod gate_09_slots;

#[cfg(kani)]
mod gate_10_node;

#[cfg(kani)]
mod gate_11_loop;

#[cfg(kani)]
mod gate_12_14_15;

#[cfg(kani)]
mod pipeline;

#[cfg(kani)]
mod decision_gate_09_slots;

#[cfg(kani)]
mod decision_gate_10_node;

#[cfg(kani)]
mod decision_gate_11_loop;

#[cfg(kani)]
mod decision_kani_capability;

#[cfg(kani)]
mod borrowed_paths;
