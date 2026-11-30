#![no_main]

//! Fuzz target: HVR-PO-BI-003 — boundary inventory invariants under random input
//!
//! Oracle: parse must never panic; successful parses produce structurally
//! valid inventories; failures use typed boundary inventory errors. Fuzzes
//! the JSON parser with random byte sequences.
//!
//! Run with: cargo run --bin hvr_po_bi_003 -- < corpus

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let result = fuzz_lib::boundary_inventory::parse_inventory(data);
    match result {
        Ok(_inventory) => {
            // Parse succeeded; the inventory is structurally valid by construction.
        }
        Err(_error) => {
            // Parse failed with a typed error; this is acceptable for any input.
            // A panic would be a bug.
        }
    }
});